//! WorkCostV1 결정적 의미 비용과 `#표준한도_v1` 후보 한도.
//!
//! 벽시계, 호스트 부하, FPS는 이 모듈의 입력이 아니다. RD186 slice 한도는
//! 영수증에 계측만 하고, sealed continuation이 생기기 전까지 집행하지 않는다.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use ddonirang_lang::model::EventDetectionPolicy;
use ddonirang_lang::{
    ConnectionMode, ContractKind, ContractMode, ExprKind, HookKind, Literal, LoweredRelationTarget,
    ModelBodyItem, ModelEventKind, ModelExprNode, QuantifierKind, Stmt, ThunkEvalMode,
};
use num_bigint::BigInt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const WORK_COST_SCHEMA: &str = "ddonirang.work_cost.v1-candidate";
pub const STANDARD_LIMIT_SCHEMA: &str = "ddonirang.standard_limit.v1-candidate";
pub const WORK_COST_BASE_DISPATCH: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkCostTableIdentity {
    pub revision: u32,
    pub content_sha256: &'static str,
}

pub const WORK_COST_TABLE: WorkCostTableIdentity = WorkCostTableIdentity {
    revision: 74,
    content_sha256: env!("DDN_WORK_COST_TABLE_SHA256"),
};

pub const E_WORK_COST_REGISTRY_MISSING_CANDIDATE: &str = "E_WORK_COST_REGISTRY_MISSING_CANDIDATE";
pub const E_WORK_COST_OVERFLOW_CANDIDATE: &str = "E_WORK_COST_OVERFLOW_CANDIDATE";
pub const E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE: &str =
    "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE";
pub const E_STANDARD_RESOURCE_PREFLIGHT_REJECTED_CANDIDATE: &str =
    "E_STANDARD_RESOURCE_PREFLIGHT_REJECTED_CANDIDATE";

/// RD186 권고값을 Owner 승인에 따라 후보 상수로 결속한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardResourceLimitsV1 {
    /// 계측 전용. 이 W1에서는 집행하지 않는다.
    pub slice_committed_madi: u64,
    /// 계측 전용. 이 W1에서는 집행하지 않는다.
    pub slice_work_cost: u64,
    /// 계측 전용. 이 W1에서는 집행하지 않는다.
    pub slice_solver_evaluations: u64,
    /// 계측 전용. 이 W1에서는 집행하지 않는다.
    pub slice_external_events: u64,
    pub call_depth: u64,
    pub created_identities: u64,
    pub public_observation_samples: u64,
    pub sealed_input_bytes: u64,
    pub result_artifact_bytes: u64,
    pub replay_capsule_bytes: u64,
}

impl StandardResourceLimitsV1 {
    pub const CANDIDATE: Self = Self {
        slice_committed_madi: 100_000,
        slice_work_cost: ddonirang_numeric::exact_decimal::STANDARD_EXACT_MATERIALIZATION_WORK,
        slice_solver_evaluations: 1_000_000,
        slice_external_events: 100_000,
        call_depth: 512,
        created_identities: 100_000,
        public_observation_samples: 2_000_000,
        sealed_input_bytes: 67_108_864,
        result_artifact_bytes: 268_435_456,
        replay_capsule_bytes: 268_435_456,
    };
}

impl Default for StandardResourceLimitsV1 {
    fn default() -> Self {
        Self::CANDIDATE
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkCostCounters {
    pub work_cost: u64,
    pub base_dispatches: u64,
    pub collection_tensor_element_visits: u64,
    pub canonical_utf8_byte_visits: u64,
    pub bigint_rational_signed_magnitude_byte_visits: u64,
    pub solver_evaluations: u64,
    pub external_events: u64,
    pub committed_madi: u64,
    pub call_depth_current: u64,
    pub call_depth_peak: u64,
    pub created_identities: u64,
    pub public_observation_samples: u64,
    pub sealed_input_bytes: u64,
    pub result_artifact_bytes: u64,
    pub replay_capsule_bytes: u64,
}

/// Baseline for a live execution slice. Renewing it does not reset any of
/// the meter's cumulative protections or its receipt counters.
#[derive(Clone)]
pub(crate) struct WorkSliceBudget {
    start: Cell<[u64; 4]>,
    max: [u64; 4],
    renewals: Cell<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WorkSlicePosition {
    pub(crate) start: [u64; 4],
    pub(crate) renewals: u64,
}

impl WorkSliceBudget {
    fn slice_counters(counters: &WorkCostCounters) -> [u64; 4] {
        [counters.committed_madi, counters.work_cost, counters.solver_evaluations, counters.external_events]
    }

    fn slice_limits(limits: StandardResourceLimitsV1) -> [u64; 4] {
        [limits.slice_committed_madi, limits.slice_work_cost,
            limits.slice_solver_evaluations, limits.slice_external_events]
    }

    fn from_position(position: WorkSlicePosition, meter: &WorkCostMeter) -> Self {
        Self {
            start: Cell::new(position.start),
            max: Self::slice_limits(meter.limits),
            renewals: Cell::new(position.renewals),
        }
    }

    pub(crate) fn begin(meter: &WorkCostMeter) -> Self {
        Self::from_position(WorkSlicePosition {
            start: Self::slice_counters(&meter.counters), renewals: 0,
        }, meter)
    }

    pub(crate) fn restore_paused(position: WorkSlicePosition, meter: &WorkCostMeter) -> Option<Self> {
        let budget = Self::from_position(position, meter);
        budget.paused_position(meter)?;
        Some(budget)
    }

    pub(crate) fn paused_position(&self, meter: &WorkCostMeter) -> Option<WorkSlicePosition> {
        self.validate_live_execution(meter).ok()?;
        self.reached(meter).then(|| WorkSlicePosition {
            start: self.start.get(), renewals: self.renewals.get(),
        })
    }

    pub(crate) fn reached(&self, meter: &WorkCostMeter) -> bool {
        Self::slice_counters(&meter.counters).into_iter().zip(self.start.get()).zip(self.max)
            .any(|((current, start), max)| current.saturating_sub(start) >= max)
    }

    pub(crate) fn remaining_work(&self, meter: &WorkCostMeter) -> u64 {
        if self.reached(meter) { return 0; }
        self.max[1].saturating_sub(meter.counters.work_cost.saturating_sub(self.start.get()[1]))
    }

    pub(crate) fn validate_live_execution(&self, meter: &WorkCostMeter) -> Result<(), WorkCostFailure> {
        let axes = ["slice_committed_madi", "slice_work_cost", "slice_solver_evaluations", "slice_external_events"];
        let current = Self::slice_counters(&meter.counters);
        let start = self.start.get();
        let admitted = Self::slice_limits(meter.limits);
        for (index, axis) in axes.into_iter().enumerate() {
            let max = self.max[index];
            let admitted = admitted[index];
            if max == 0 {
                return Err(meter.failure(E_STANDARD_RESOURCE_PREFLIGHT_REJECTED_CANDIDATE, axis, 0, Some(0)));
            }
            if max != admitted {
                return Err(meter.failure(E_STANDARD_RESOURCE_PREFLIGHT_REJECTED_CANDIDATE, axis, max, Some(admitted)));
            }
            if start[index] > current[index] {
                return Err(meter.failure(E_STANDARD_RESOURCE_PREFLIGHT_REJECTED_CANDIDATE, axis, start[index], Some(current[index])));
            }
        }
        Ok(())
    }

    pub(crate) fn resume_verified(&self, sealed: Self, meter: &WorkCostMeter) {
        self.renewals.set(sealed.renewals.get());
        self.renew(meter);
    }

    pub(crate) fn renew(&self, meter: &WorkCostMeter) {
        self.start.set(Self::slice_counters(&meter.counters));
        self.renewals.set(self.renewals.get().saturating_add(1));
    }

    pub(crate) fn renewals(&self) -> u64 {
        self.renewals.get()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkCostReceipt {
    pub schema: &'static str,
    pub standard_limit_schema: &'static str,
    pub cost_table: WorkCostTableIdentity,
    pub counters: WorkCostCounters,
    pub limits: StandardResourceLimitsV1,
    pub slice_limits_enforced: bool,
    pub continuation_present: bool,
    pub semantic_memory_limit_present: bool,
    pub independent_result_row_limit_present: bool,
    pub rd206_resource_capability: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkCostFailure {
    pub code: &'static str,
    pub resource: String,
    pub actual: u64,
    pub limit: Option<u64>,
    pub receipt: WorkCostReceipt,
}

impl std::fmt::Display for WorkCostFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: resource={}, actual={}, limit={}",
            self.code,
            self.resource,
            self.actual,
            self.limit
                .map(|value| value.to_string())
                .unwrap_or_else(|| "none".to_string())
        )
    }
}

impl std::error::Error for WorkCostFailure {}

#[derive(Debug, Clone)]
pub struct WorkCostMeter {
    counters: WorkCostCounters,
    limits: StandardResourceLimitsV1,
    rd206_resource_capability: bool,
    slice_limits_enforced: bool,
}

impl Default for WorkCostMeter {
    fn default() -> Self {
        Self::new(StandardResourceLimitsV1::CANDIDATE)
    }
}

// Only the standalone Windows CLI installs this handler. The control thread
// must not allocate, print, or touch the evaluator's staged world.
#[cfg(windows)]
#[doc(hidden)]
pub mod cli_interrupt {
    use std::sync::atomic::{AtomicBool, Ordering};

    static REQUESTED: AtomicBool = AtomicBool::new(false);
    thread_local! {
        static ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
    }

    extern "system" fn on_control(event: u32) -> i32 {
        if event != 0 { return 0; } // CTRL_C_EVENT only
        REQUESTED.store(true, Ordering::Release);
        1
    }

    pub struct Guard(std::marker::PhantomData<std::rc::Rc<()>>);

    impl Guard {
        pub fn install() -> std::io::Result<Self> {
            REQUESTED.store(false, Ordering::Release);
            // The callback is static and uses only an atomic flag.
            if unsafe { SetConsoleCtrlHandler(on_control, 1) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            ACTIVE.with(|active| active.set(true));
            Ok(Self(std::marker::PhantomData))
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            ACTIVE.with(|active| active.set(false));
            // Remove only our own handler, leaving the previous chain intact.
            unsafe { SetConsoleCtrlHandler(on_control, 0); }
        }
    }

    pub(super) fn requested() -> bool {
        REQUESTED.load(Ordering::Acquire) && ACTIVE.with(|active| active.get())
    }

    #[cfg(test)]
    pub(crate) fn with_requested_interrupt<T>(run: impl FnOnce() -> T) -> T {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                ACTIVE.with(|active| active.set(false));
                REQUESTED.store(false, Ordering::Release);
            }
        }
        let _reset = Reset;
        ACTIVE.with(|active| active.set(true));
        assert_eq!(on_control(0), 1);
        run()
    }

    #[cfg(test)]
    #[test]
    fn ctrl_c_stops_work_without_changing_the_receipt() {
        let mut meter = super::WorkCostMeter::default();
        let before = meter.receipt().counters.bigint_rational_signed_magnitude_byte_visits;
        assert_eq!(on_control(1), 0);
        let failure = with_requested_interrupt(|| meter.charge_exact_magnitude_visits(1).unwrap_err());
        assert_eq!(failure.code, "E_EXECUTION_CANCELLED");
        assert_eq!(meter.receipt().counters.bigint_rational_signed_magnitude_byte_visits, before);
        assert!(meter.charge_exact_magnitude_visits(1).is_ok());
    }
}

impl WorkCostMeter {
    pub fn new(limits: StandardResourceLimitsV1) -> Self {
        Self {
            counters: WorkCostCounters::default(),
            limits,
            rd206_resource_capability: false,
            slice_limits_enforced: false,
        }
    }

    pub(crate) fn from_receipt_parts(
        counters: WorkCostCounters,
        limits: StandardResourceLimitsV1,
        rd206_resource_capability: bool,
        slice_limits_enforced: bool,
    ) -> Self {
        Self {
            counters,
            limits,
            rd206_resource_capability,
            slice_limits_enforced,
        }
    }

    /// Only the execution owner installs an admitted slice on its actual meter.
    /// A standalone counter, preflight, or unstarted execution remains false.
    pub(crate) fn admit_work_slice(&mut self, budget: &WorkSliceBudget) -> Result<(), WorkCostFailure> {
        budget.validate_live_execution(self)?;
        self.slice_limits_enforced = true;
        Ok(())
    }

    /// RD-206의 표준 profile 제품 경로가 이 meter를 공통 WorkCostV1 owner로
    /// 실제 사용한다고 확인한 뒤에만 호출한다. 일반 runtime의 기본값은 false다.
    pub fn authorize_rd206_resource_capability(&mut self) {
        self.rd206_resource_capability = true;
    }

    /// A fresh explicit run retains its admitted source and limits, not the
    /// counters accumulated by the previous run or a partially prepared madi.
    pub(crate) fn reset_for_new_run(&mut self) {
        self.counters = WorkCostCounters {
            sealed_input_bytes: self.counters.sealed_input_bytes,
            ..WorkCostCounters::default()
        };
        self.slice_limits_enforced = false;
    }

    pub fn receipt(&self) -> WorkCostReceipt {
        WorkCostReceipt {
            schema: WORK_COST_SCHEMA,
            standard_limit_schema: STANDARD_LIMIT_SCHEMA,
            cost_table: WORK_COST_TABLE,
            counters: self.counters.clone(),
            limits: self.limits,
            slice_limits_enforced: self.slice_limits_enforced,
            continuation_present: false,
            semantic_memory_limit_present: false,
            independent_result_row_limit_present: false,
            rd206_resource_capability: self.rd206_resource_capability,
        }
    }

    fn failure(
        &self,
        code: &'static str,
        resource: impl Into<String>,
        actual: u64,
        limit: Option<u64>,
    ) -> WorkCostFailure {
        WorkCostFailure {
            code,
            resource: resource.into(),
            actual,
            limit,
            receipt: self.receipt(),
        }
    }

    fn checked_add(target: &mut u64, amount: u64) -> Option<u64> {
        let next = target.checked_add(amount)?;
        *target = next;
        Some(next)
    }

    pub fn charge_dispatch(&mut self) -> Result<(), WorkCostFailure> {
        #[cfg(windows)]
        if cli_interrupt::requested() {
            return Err(self.failure("E_EXECUTION_CANCELLED", "Ctrl+C", 0, None));
        }
        let next_dispatches = self
            .counters
            .base_dispatches
            .checked_add(1)
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "base_dispatches",
                    u64::MAX,
                    None,
                )
            })?;
        let next_work = self
            .counters
            .work_cost
            .checked_add(WORK_COST_BASE_DISPATCH)
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "base_dispatch",
                    u64::MAX,
                    None,
                )
            })?;
        self.counters.base_dispatches = next_dispatches;
        self.counters.work_cost = next_work;
        Ok(())
    }

    pub fn charge_element_visits(&mut self, visits: usize) -> Result<(), WorkCostFailure> {
        let visits = u64::try_from(visits).map_err(|_| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "collection_tensor_element_visits",
                u64::MAX,
                None,
            )
        })?;
        let next_visits = self
            .counters
            .collection_tensor_element_visits
            .checked_add(visits)
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "collection_tensor_element_visits",
                    u64::MAX,
                    None,
                )
            })?;
        let next_work = self.counters.work_cost.checked_add(visits).ok_or_else(|| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "collection_tensor_element_visits",
                u64::MAX,
                None,
            )
        })?;
        self.counters.collection_tensor_element_visits = next_visits;
        self.counters.work_cost = next_work;
        Ok(())
    }

    pub fn charge_canonical_utf8_bytes(&mut self, text: &str) -> Result<(), WorkCostFailure> {
        self.charge_utf8_byte_count(text.len())
    }

    pub(crate) fn charge_utf8_byte_count(&mut self, bytes: usize) -> Result<(), WorkCostFailure> {
        let visits = u64::try_from(bytes).map_err(|_| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "canonical_utf8_byte_visits",
                u64::MAX,
                None,
            )
        })?;
        let next_visits = self
            .counters
            .canonical_utf8_byte_visits
            .checked_add(visits)
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "canonical_utf8_byte_visits",
                    u64::MAX,
                    None,
                )
            })?;
        let next_work = self.counters.work_cost.checked_add(visits).ok_or_else(|| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "canonical_utf8_byte_visits",
                u64::MAX,
                None,
            )
        })?;
        self.counters.canonical_utf8_byte_visits = next_visits;
        self.counters.work_cost = next_work;
        Ok(())
    }

    /// 부호 한 바이트와 최소 big-endian magnitude 바이트를 센다. 0도 부호
    /// 한 바이트를 가진다.
    pub fn canonical_signed_magnitude_bytes(value: &BigInt) -> u64 {
        // Canonical zero has one magnitude byte in num-bigint as well.
        1u64.saturating_add(value.bits().div_ceil(8).max(1))
    }

    /// An indivisible exact-number primitive must fit the standard work
    /// allowance even if the caller renews a smaller execution slice.
    pub(crate) fn preflight_exact_primitive_work(&self, minimum: u64) -> Result<(), WorkCostFailure> {
        self.enforce_cumulative(
            "exact_rational_primitive_work", minimum,
            StandardResourceLimitsV1::CANDIDATE.slice_work_cost,
        )
    }

    pub(crate) fn preflight_exact_number_memory(&self, bytes: u64) -> Result<(), WorkCostFailure> {
        self.enforce_cumulative("exact_number_logical_memory_bytes", bytes, ddonirang_numeric::exact_work::NUMERIC_MEMORY_LIMIT)
    }

    pub fn charge_bigint_rational_primitive(
        &mut self,
        operands: &[&BigInt],
        results: &[&BigInt],
    ) -> Result<(), WorkCostFailure> {
        let amount = operands
            .iter()
            .chain(results.iter())
            .try_fold(0u64, |sum, value| {
                sum.checked_add(Self::canonical_signed_magnitude_bytes(value))
            })
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "bigint_rational_signed_magnitude_byte_visits",
                    u64::MAX,
                    None,
                )
            })?;
        self.charge_exact_magnitude_visits(amount)
    }

    pub(crate) fn charge_exact_magnitude_visits(&mut self, amount: u64) -> Result<(), WorkCostFailure> {
        #[cfg(windows)]
        if cli_interrupt::requested() {
            return Err(self.failure("E_EXECUTION_CANCELLED", "Ctrl+C", 0, None));
        }
        self.preflight_exact_primitive_work(amount)?;
        let next_visits = self
            .counters
            .bigint_rational_signed_magnitude_byte_visits
            .checked_add(amount)
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "bigint_rational_signed_magnitude_byte_visits",
                    u64::MAX,
                    None,
                )
            })?;
        let next_work = self.counters.work_cost.checked_add(amount).ok_or_else(|| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "bigint_rational_signed_magnitude_byte_visits",
                u64::MAX,
                None,
            )
        })?;
        self.counters.bigint_rational_signed_magnitude_byte_visits = next_visits;
        self.counters.work_cost = next_work;
        Ok(())
    }

    /// 별도 결정적 counter다. 같은 solver evaluation에 primitive surcharge를
    /// 중복 부과하지 않는다.
    pub fn charge_solver_evaluations(&mut self, evaluations: u64) -> Result<(), WorkCostFailure> {
        if Self::checked_add(&mut self.counters.solver_evaluations, evaluations).is_none() {
            return Err(self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "solver_evaluations",
                u64::MAX,
                None,
            ));
        }
        Ok(())
    }

    pub fn note_committed_madi(&mut self) -> Result<(), WorkCostFailure> {
        if Self::checked_add(&mut self.counters.committed_madi, 1).is_none() {
            return Err(self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "committed_madi",
                u64::MAX,
                None,
            ));
        }
        Ok(())
    }

    pub fn note_external_events(&mut self, count: usize) -> Result<(), WorkCostFailure> {
        let count = u64::try_from(count).map_err(|_| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "external_events",
                u64::MAX,
                None,
            )
        })?;
        if Self::checked_add(&mut self.counters.external_events, count).is_none() {
            return Err(self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "external_events",
                u64::MAX,
                None,
            ));
        }
        Ok(())
    }

    pub fn enter_call(&mut self) -> Result<(), WorkCostFailure> {
        let next = self
            .counters
            .call_depth_current
            .checked_add(1)
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "call_depth",
                    u64::MAX,
                    Some(self.limits.call_depth),
                )
            })?;
        if next > self.limits.call_depth {
            return Err(self.failure(
                E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE,
                "call_depth",
                next,
                Some(self.limits.call_depth),
            ));
        }
        self.counters.call_depth_current = next;
        self.counters.call_depth_peak = self.counters.call_depth_peak.max(next);
        Ok(())
    }

    pub fn exit_call(&mut self) {
        self.counters.call_depth_current = self.counters.call_depth_current.saturating_sub(1);
    }

    fn enforce_cumulative(
        &self,
        resource: &'static str,
        amount: u64,
        limit: u64,
    ) -> Result<(), WorkCostFailure> {
        if amount > limit {
            return Err(self.failure(
                E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE,
                resource,
                amount,
                Some(limit),
            ));
        }
        Ok(())
    }

    pub fn note_created_identity(&mut self) -> Result<(), WorkCostFailure> {
        let next = self
            .counters
            .created_identities
            .checked_add(1)
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "created_identities",
                    u64::MAX,
                    Some(self.limits.created_identities),
                )
            })?;
        self.enforce_cumulative("created_identities", next, self.limits.created_identities)?;
        self.counters.created_identities = next;
        Ok(())
    }

    pub fn note_public_observation_samples(&mut self, count: usize) -> Result<(), WorkCostFailure> {
        let count = u64::try_from(count).map_err(|_| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "public_observation_samples",
                u64::MAX,
                Some(self.limits.public_observation_samples),
            )
        })?;
        let next = self
            .counters
            .public_observation_samples
            .checked_add(count)
            .ok_or_else(|| {
                self.failure(
                    E_WORK_COST_OVERFLOW_CANDIDATE,
                    "public_observation_samples",
                    u64::MAX,
                    Some(self.limits.public_observation_samples),
                )
            })?;
        self.enforce_cumulative(
            "public_observation_samples",
            next,
            self.limits.public_observation_samples,
        )?;
        self.counters.public_observation_samples = next;
        Ok(())
    }

    pub fn set_sealed_input_bytes(&mut self, bytes: usize) -> Result<(), WorkCostFailure> {
        let next = u64::try_from(bytes).map_err(|_| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "sealed_input_bytes",
                u64::MAX,
                Some(self.limits.sealed_input_bytes),
            )
        })?;
        self.enforce_cumulative("sealed_input_bytes", next, self.limits.sealed_input_bytes)?;
        self.counters.sealed_input_bytes = next;
        Ok(())
    }

    pub fn set_result_artifact_bytes(&mut self, bytes: usize) -> Result<(), WorkCostFailure> {
        let next = u64::try_from(bytes).map_err(|_| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "result_artifact_bytes",
                u64::MAX,
                Some(self.limits.result_artifact_bytes),
            )
        })?;
        self.enforce_cumulative(
            "result_artifact_bytes",
            next,
            self.limits.result_artifact_bytes,
        )?;
        self.counters.result_artifact_bytes = next;
        Ok(())
    }

    pub fn set_replay_capsule_bytes(&mut self, bytes: usize) -> Result<(), WorkCostFailure> {
        let next = u64::try_from(bytes).map_err(|_| {
            self.failure(
                E_WORK_COST_OVERFLOW_CANDIDATE,
                "replay_capsule_bytes",
                u64::MAX,
                Some(self.limits.replay_capsule_bytes),
            )
        })?;
        self.enforce_cumulative(
            "replay_capsule_bytes",
            next,
            self.limits.replay_capsule_bytes,
        )?;
        self.counters.replay_capsule_bytes = next;
        Ok(())
    }

    pub fn host_preflight_rejected(&self, fact: impl Into<String>) -> WorkCostFailure {
        self.failure(
            E_STANDARD_RESOURCE_PREFLIGHT_REJECTED_CANDIDATE,
            fact,
            0,
            None,
        )
    }

    pub fn registry_missing(&self, row: impl Into<String>) -> WorkCostFailure {
        self.failure(E_WORK_COST_REGISTRY_MISSING_CANDIDATE, row, 0, None)
    }
}

/// match에 wildcard를 두지 않는다. 새 실행 가능 문장 변형은 이 원장을 먼저
/// 갱신하지 않으면 컴파일되지 않는다.
pub fn stmt_registry_key(stmt: &Stmt) -> &'static str {
    match stmt {
        Stmt::SumDefinition { .. } => "stmt.sum_definition",
        Stmt::SumMatch { .. } => "stmt.sum_match",
        Stmt::DeclBlock { .. } => "stmt.decl_block",
        Stmt::Definition { .. } | Stmt::DerivedBinding {..} => "stmt.definition",
        Stmt::Mutate { .. } => "stmt.mutate",
        Stmt::ResultFlow { .. } => "stmt.result_flow",
        Stmt::Expr { .. } => "stmt.expr",
        Stmt::Receive { .. } => "stmt.receive",
        Stmt::Send { .. } => "stmt.send",
        Stmt::Show { .. } => "stmt.show",
        Stmt::Inspect { .. } => "stmt.inspect",
        Stmt::PublicObservation { .. } => "stmt.public_observation",
        Stmt::MetaBlock { .. } => "stmt.meta_block",
        Stmt::Pragma { .. } => "stmt.pragma",
        Stmt::Return { .. } => "stmt.return",
        Stmt::If { .. } => "stmt.if",
        Stmt::Try { .. } => "stmt.try",
        Stmt::Choose { .. } => "stmt.choose",
        Stmt::Repeat { .. } => "stmt.repeat",
        Stmt::While { .. } => "stmt.while",
        Stmt::ForEach { .. } => "stmt.for_each",
        Stmt::Quantifier { .. } => "stmt.quantifier",
        Stmt::Finish { .. } => "stmt.finish",
        Stmt::Break { .. } => "stmt.break",
        Stmt::ContinueLoop { .. } => "stmt.continue_loop",
        Stmt::Contract { .. } => "stmt.contract",
        Stmt::Guard { .. } => "stmt.guard",
        Stmt::RequiredBlock { .. } => "stmt.required_block",
        Stmt::BeatBlock { .. } => "stmt.beat_block",
        Stmt::Hook { .. } => "stmt.hook",
        Stmt::HookWhenBecomes { .. } => "stmt.hook_when_becomes",
        Stmt::HookWhile { .. } => "stmt.hook_while",
        Stmt::LifecycleBlock { .. } => "stmt.lifecycle_block",
    }
}

pub fn expr_registry_key(expr: &ExprKind) -> &'static str {
    match expr {
        ExprKind::MathematicalSet(_) => "expr.mathematical_set",
        ExprKind::SumBranchValue { .. } => "expr.sum_branch_value",
        ExprKind::Tensor(_) => "expr.tensor",
        ExprKind::MultiAxisSelection(_) => "expr.tensor_selection",
        ExprKind::Literal(_) => "expr.literal",
        ExprKind::Var(_) => "expr.var",
        ExprKind::FieldAccess { .. } => "expr.field_access",
        ExprKind::SeedLiteral { .. } => "expr.seed_literal",
        ExprKind::Call { .. } => "expr.call",
        ExprKind::CollectionConstructor { .. } | ExprKind::TupleConstructor { .. } => "expr.collection_constructor",
        ExprKind::SelectionPlace { .. } => "expr.selection_place",
        ExprKind::Choice { .. } => "expr.choice",
        ExprKind::Infix { .. } => "expr.infix",
        ExprKind::Suffix { .. } => "expr.suffix",
        ExprKind::FunctionBlock{..} => "expr.function_block",
        ExprKind::Thunk(_) => "expr.thunk",
        ExprKind::Eval { .. } => "expr.eval",
        ExprKind::Pipe { .. } => "expr.pipe",
        ExprKind::FlowValue => "expr.flow_value",
        ExprKind::Pack { .. } | ExprKind::ProductConstruction { .. } => "expr.pack",
        ExprKind::Assertion(_) => "expr.assertion",
        ExprKind::StateMachineSpec(_) => "expr.state_machine_spec",
        ExprKind::StateMachine(_) => "expr.state_machine",
        ExprKind::Formula(_) => "expr.formula",
        ExprKind::Template(_) => "expr.template",
        ExprKind::TemplateRender { .. } => "expr.template_render",
        ExprKind::FormulaEval { .. } => "expr.formula_eval",
        ExprKind::Nuance { .. } => "expr.nuance",
    }
}

pub fn literal_registry_key(literal: &Literal) -> &'static str {
    match literal {
        Literal::Int(_) => "literal.int",
        Literal::Fixed64(_) => "literal.fixed64",
        Literal::ExactDecimal { .. } | Literal::ExactInteger { .. } | Literal::Binary64 { .. } => "literal.fixed64",
        Literal::String(_) => "literal.string",
        Literal::Bytes(_) => "literal.bytes",
        Literal::Bool(_) => "literal.bool",
        Literal::Atom(_) => "literal.atom",
        Literal::Regex(_) => "literal.regex",
        Literal::Resource(_) => "literal.resource",
        Literal::None => "literal.none",
    }
}

pub fn model_expr_registry_key(node: &ModelExprNode) -> &'static str {
    match node {
        ModelExprNode::Number { .. } => "model_expr.number",
        ModelExprNode::String(_) => "model_expr.string",
        ModelExprNode::Atom(_) => "model_expr.atom",
        ModelExprNode::Path(_) => "model_expr.path",
        ModelExprNode::Derivative(_) => "model_expr.derivative",
        ModelExprNode::Unary { .. } => "model_expr.unary",
        ModelExprNode::Binary { .. } => "model_expr.binary",
        ModelExprNode::Group(_) => "model_expr.group",
    }
}

pub fn thunk_eval_mode_registry_key(mode: &ThunkEvalMode) -> &'static str {
    match mode {
        ThunkEvalMode::Value => "thunk_eval.value",
        ThunkEvalMode::Bool => "thunk_eval.bool",
        ThunkEvalMode::Not => "thunk_eval.not",
        ThunkEvalMode::Do => "thunk_eval.do",
        ThunkEvalMode::Pipe => "thunk_eval.pipe",
    }
}

pub fn contract_kind_registry_key(kind: &ContractKind) -> &'static str {
    match kind {
        ContractKind::Pre => "contract.pre",
        ContractKind::Post => "contract.post",
    }
}

pub fn contract_mode_registry_key(mode: &ContractMode) -> &'static str {
    match mode {
        ContractMode::Abort => "contract_mode.abort",
        ContractMode::Alert => "contract_mode.alert",
    }
}

pub fn quantifier_registry_key(kind: &QuantifierKind) -> &'static str {
    match kind {
        QuantifierKind::ForAll => "quantifier.for_all",
        QuantifierKind::Exists => "quantifier.exists",
        QuantifierKind::ExistsUnique => "quantifier.exists_unique",
    }
}

pub fn hook_registry_key(kind: &HookKind) -> &'static str {
    match kind {
        HookKind::Start => "hook.start",
        HookKind::End => "hook.end",
        HookKind::EveryMadi => "hook.every_madi",
        HookKind::EveryNMadi(_) => "hook.every_n_madi",
    }
}

pub fn model_body_item_registry_key(item: &ModelBodyItem) -> &'static str {
    match item {
        ModelBodyItem::Declaration(_) => "model_body.declaration",
        ModelBodyItem::Unknown(_) => "model_body.unknown",
        ModelBodyItem::Relation(_) => "model_body.relation",
        ModelBodyItem::Event(_) => "model_body.event",
        ModelBodyItem::Connection(_) => "model_body.connection",
    }
}

pub fn lowered_relation_target_registry_key(target: &LoweredRelationTarget) -> &'static str {
    match target {
        LoweredRelationTarget::Algebraic(_) => "model_relation.algebraic",
        LoweredRelationTarget::Derivative(_) => "model_relation.derivative",
    }
}

pub fn model_event_kind_registry_key(kind: &ModelEventKind) -> &'static str {
    match kind {
        ModelEventKind::Becomes => "model_event.becomes",
        ModelEventKind::While => "model_event.while",
        ModelEventKind::EveryMadi(_) => "model_event.every_madi",
        ModelEventKind::CrossingBoth => "model_event.crossing_both",
    }
}

pub fn event_detection_registry_key(policy: &EventDetectionPolicy) -> &'static str {
    match policy {
        EventDetectionPolicy::FalseToTrueTransition => "model_event.false_to_true",
        EventDetectionPolicy::WhileGuard => "model_event.while_guard",
        EventDetectionPolicy::MadiInterval(_) => "model_event.madi_interval",
        EventDetectionPolicy::BidirectionalContinuousCrossing => {
            "model_event.bidirectional_crossing"
        }
    }
}

pub fn connection_mode_registry_key(mode: &ConnectionMode) -> &'static str {
    match mode {
        ConnectionMode::Equal => "model_connection.equal",
        ConnectionMode::Flow => "model_connection.flow",
        ConnectionMode::ReverseFlow => "model_connection.reverse_flow",
    }
}

pub const STDLIB_SIGNATURE_ROW_COUNT_V1: usize = 256;
pub const STDLIB_SIGNATURE_ROW_COUNT_ALPHA2: usize = 268;
pub const STDLIB_SIGNATURE_ROW_COUNT_ALPHA3: usize = 272;
// RD-656: exactly two reviewed UTF-8 callables, without rewriting Alpha seals.
pub const STDLIB_SIGNATURE_ROW_COUNT_BETA1: usize = 275;
// Approved XY2 append-only signature seal; historical seals unchanged.
pub const STDLIB_SIGNATURE_ROW_COUNT_XY_R1: usize = STDLIB_SIGNATURE_ROW_COUNT_BETA1 + 2;
pub const VIEW_SIGNATURE_LEDGER_SHA256_XY_R1: &str = "de7646bf4f7fb539a626ad52d207f24d1224f9dc6a0fe8ab4b2d4cc43916e30d";
// Adopted static image role appends one row; prior seals remain exact.
pub const STDLIB_SIGNATURE_ROW_COUNT_STATIC_PNG_R1: usize = STDLIB_SIGNATURE_ROW_COUNT_XY_R1 + 1;
pub const VIEW_SIGNATURE_LEDGER_SHA256_STATIC_PNG_R1: &str = "e18cde5efda5c78df6713b477877546866f3278717b6fbe0340b625488ce8838";
pub const STDLIB_BASE_ROW_COUNT_BETA1: usize = 258;
pub const STDLIB_BASE_LEDGER_SHA256_BETA1: &str =
    "233e69e2dcbe0843bda12edb08db87186770ea108df37722a61763ebad8d986c";
// A3-TIME-P1: RD-136 typed time constructors plus optional time pins.
// Keep the Alpha2 and closed V1 seals as historical boundaries.
pub const VIEW_SIGNATURE_LEDGER_SHA256_ALPHA3: &str =
    "a2aa371782b9817188cbb969c1a99e6573e99e6bcb32a55bd37ebe13701bd980";
pub const LOGICAL_INPUT_SIGNATURE_LEDGER_SHA256_ALPHA2: &str =
    "a7c266477fa661dcdcf48e2143528afc9d3b531ff1c3d6bc36e1930faf9d17ab";
// A3-P4 provisional explicit channel-to-alert binding; no Alpha2 seal change.
pub const LOGICAL_INPUT_SIGNATURE_LEDGER_SHA256_ALPHA3: &str =
    "dacd6eafea5a2cb8de4256176855c57a300e7946c39efe8f34bbaa06560e43d9";
// Approved B1 phase query; historical Alpha2/Alpha3 seals stay unchanged.
pub const LOGICAL_INPUT_SIGNATURE_LEDGER_SHA256_BETA1: &str =
    "da88bfbd4ee9c29ed425e4e4d124fa66640e9f9fdfe39da4b885de9af17e3a5a";
// v1.8 trial: preserve all previous logical input seals.
const LOGICAL_INPUT_SIGNATURE_LEDGER_SHA256_PRESSED_KEYS: &str =
    "c5e614817d346e0ac39b554ff905b99954cc6fa2ed34c166871a8d8d3a2d560c";
// 기존 V1 봉인을 유지한 채 RD-123/RD-520 생성자를 별도로 봉인한다.
pub const VIEW_SIGNATURE_LEDGER_SHA256_ALPHA2: &str =
    "3b59752370ca506e9517deacb8fa106c057f639d2cde1af675df40de5f2b25e3";
/// G2 source inventory hash. The source-text extractor retained one trailing
/// comma in a multiline parameter row, so product totality uses the semantic
/// signature hash below rather than treating Rust formatting as runtime identity.
pub const STDLIB_SOURCE_INVENTORY_LEDGER_SHA256_V1: &str =
    "4220c2f4348d95e9a91905823e6dca44aae74e05a0e58d26570cb935ce644772";
pub const STDLIB_SIGNATURE_LEDGER_SHA256_V1: &str =
    "7e1bb12e2063b6ed3855d7ebccfc83d29ee70c168f46e981d95e18aec07d2794";

fn stdlib_signature_rows() -> Vec<(&'static str, ddonirang_lang::stdlib::FunctionSig)> {
    let mut rows = Vec::new();
    macro_rules! extend_group {
        ($group:literal, $function:path) => {
            rows.extend($function().into_iter().map(|signature| ($group, signature)));
        };
    }
    extend_group!(
        "string_function_sigs",
        ddonirang_lang::stdlib::string_function_sigs
    );
    extend_group!(
        "text_boundary_function_sigs",
        ddonirang_lang::stdlib::text_boundary_function_sigs
    );
    extend_group!(
        "regex_function_sigs",
        ddonirang_lang::stdlib::regex_function_sigs
    );
    extend_group!(
        "language_core_collection_constructor_sigs",
        ddonirang_lang::stdlib::language_core_collection_constructor_sigs
    );
    extend_group!(
        "list_function_sigs",
        ddonirang_lang::stdlib::list_function_sigs
    );
    extend_group!(
        "container_function_sigs",
        ddonirang_lang::stdlib::container_function_sigs
    );
    extend_group!(
        "stream_function_sigs",
        ddonirang_lang::stdlib::stream_function_sigs
    );
    extend_group!(
        "input_function_sigs",
        ddonirang_lang::stdlib::input_function_sigs
    );
    extend_group!(
        "grid_function_sigs",
        ddonirang_lang::stdlib::grid_function_sigs
    );
    extend_group!(
        "block_piece_function_sigs",
        ddonirang_lang::stdlib::block_piece_function_sigs
    );
    extend_group!(
        "physics_1d_function_sigs",
        ddonirang_lang::stdlib::physics_1d_function_sigs
    );
    extend_group!(
        "resource_function_sigs",
        ddonirang_lang::stdlib::resource_function_sigs
    );
    extend_group!(
        "random_function_sigs",
        ddonirang_lang::stdlib::random_function_sigs
    );
    extend_group!(
        "grid_game_state_function_sigs",
        ddonirang_lang::stdlib::grid_game_state_function_sigs
    );
    extend_group!(
        "grid_game_playable_function_sigs",
        ddonirang_lang::stdlib::grid_game_playable_function_sigs
    );
    extend_group!(
        "math_function_sigs",
        ddonirang_lang::stdlib::math_function_sigs
    );
    extend_group!("scalar_math_function_sigs", ddonirang_lang::stdlib::scalar_math_function_sigs);
    extend_group!("t24_statistics_function_sigs", ddonirang_lang::stdlib::t24_statistics_function_sigs);
    extend_group!("list_extrema_function_sigs", ddonirang_lang::stdlib::list_extrema_function_sigs);
    extend_group!(
        "pack_function_sigs",
        ddonirang_lang::stdlib::pack_function_sigs
    );
    extend_group!(
        "transform_function_sigs",
        ddonirang_lang::stdlib::transform_function_sigs
    );
    extend_group!(
        "connect_relation_function_sigs",
        ddonirang_lang::stdlib::connect_relation_function_sigs
    );
    extend_group!(
        "logic_function_sigs",
        ddonirang_lang::stdlib::logic_function_sigs
    );
    extend_group!(
        "age1_runtime_function_sigs",
        ddonirang_lang::stdlib::age1_runtime_function_sigs
    );
    extend_group!(
        "numeric_type_constructor_sigs",
        ddonirang_lang::stdlib::numeric_type_constructor_sigs
    );
    extend_group!("view_function_sigs", ddonirang_lang::stdlib::view_function_sigs);
    extend_group!("logical_input_function_sigs", ddonirang_lang::stdlib::logical_input_function_sigs);
    extend_group!("data_text_function_sigs", ddonirang_lang::stdlib::data_text_function_sigs);
    extend_group!("deterministic_random_function_sigs", ddonirang_lang::stdlib::deterministic_random_function_sigs);
    rows.extend(ddonirang_lang::stdlib::source_snapshot::EXPORTS.iter()
        .map(|export| ("source_snapshot_function_sigs", export.signature.clone())));
    rows
}

fn signature_ledger_rows(rows: Vec<(&'static str, ddonirang_lang::stdlib::FunctionSig)>) -> String {
    let mut ledger_rows = Vec::new();
    for (group, sig) in rows {
        let params = sig
            .params
            .iter()
            .map(|param| format!("\"{param}\""))
            .collect::<Vec<_>>()
            .join(",");
        ledger_rows.push(format!("{}|{}|{}|{}", group, sig.name, params, sig.ret));
    }
    ledger_rows.join("\n")
}

pub fn stdlib_signature_ledger_sha256() -> String {
    hex::encode(Sha256::digest(signature_ledger_rows(stdlib_signature_rows()).as_bytes()))
}

pub fn verify_stdlib_registry_totality() -> Result<(), WorkCostFailure> {
    // These signatures and expected seals are compiled into this executable,
    // not supplied by a project or input tape. Rechecking their full SHA-256
    // ledger on every dispatch changes physical cost, not semantic WorkCost.
    // Cache the complete Result so a failed seal remains fail-closed as well.
    static VERIFIED: OnceLock<Result<(), WorkCostFailure>> = OnceLock::new();
    VERIFIED.get_or_init(verify_stdlib_registry_totality_uncached).clone()
}

pub const STDLIB_SIGNATURE_ROW_COUNT_SPACE3_R1:usize=STDLIB_SIGNATURE_ROW_COUNT_STATIC_PNG_R1+3;
pub const VIEW_SIGNATURE_LEDGER_SHA256_SPACE3_R1:&str="189429fc7bd64266e15503dd6473bee8b69ea3322750649a8bca06e9f959e565";

const SCALAR_MATH_SIGNATURE_ROW_COUNT_R1: usize = 14;
const SCALAR_MATH_SIGNATURE_LEDGER_SHA256_R1: &str =
    "622394a1ab5a6dc626e8dd5f71878d6674bce45b59a4b62964a3c7ceae9a7682";
const STDLIB_SIGNATURE_ROW_COUNT_MATH_NAMES_R1: usize =
    STDLIB_SIGNATURE_ROW_COUNT_SPACE3_R1 + SCALAR_MATH_SIGNATURE_ROW_COUNT_R1;

// Retiring five PreV25 reset signatures changes the active base seal only.
const STDLIB_RETIRED_RESET_SIGNATURES: usize = 5;
const STDLIB_BASE_ROW_COUNT_RESET_RETIREMENT: usize =
    STDLIB_BASE_ROW_COUNT_BETA1 - STDLIB_RETIRED_RESET_SIGNATURES;
const STDLIB_BASE_LEDGER_SHA256_RESET_RETIREMENT: &str =
    "168ef7d34f62f3497bd0440168e1894a6660c08557d8ee448daa771cd5ba5550";
const STDLIB_SIGNATURE_ROW_COUNT_RESET_RETIREMENT: usize =
    STDLIB_SIGNATURE_ROW_COUNT_MATH_NAMES_R1 - STDLIB_RETIRED_RESET_SIGNATURES;

// RD-476 removes the migration-only spelling from the active public ledger.
const STDLIB_BASE_ROW_COUNT_MAP_LOOKUP_R1: usize = STDLIB_BASE_ROW_COUNT_RESET_RETIREMENT - 1;
const STDLIB_BASE_LEDGER_SHA256_MAP_LOOKUP_R1: &str =
    "85d7f3662c696e1994549bf5f8a8b804b4ca35c0b17a44b30c131a40e4c25995";
const STDLIB_SIGNATURE_ROW_COUNT_MAP_LOOKUP_R1: usize = STDLIB_SIGNATURE_ROW_COUNT_RESET_RETIREMENT - 1;

const STDLIB_SIGNATURE_ROW_COUNT_BAR_R1: usize = STDLIB_SIGNATURE_ROW_COUNT_MAP_LOOKUP_R1 + 1;
const BAR_SIGNATURE_LEDGER_SHA256_R1: &str = "c37c4e8af1f3e8f93dd323c526107117d942ed7505bec0a427f6fc5b63967f79";

const SEGMENT_SIGNATURE_LEDGER_SHA256_R1: &str = "fff35687530da4df1ccf587ea17fd3f5b86a5b2eb7a1883e1dff4bdd34414bcd";

const SCATTER_DISPLAY_UNITS_LEDGER_SHA256: &str = "2946c66b5cbf3ec99f7d3ae0a32dc4a80fab3079df1658c086c24d71b5014a97";

const TIMELINE_SIGNATURE_LEDGER_SHA256: &str = "33e00cd5868b6c1255336b69de3f52f86067bd41c7c79728c76184a389af88f3";

const SOURCE_SNAPSHOT_SIGNATURE_COUNT: usize = 5;
const SOURCE_SNAPSHOT_SIGNATURE_HASH: &str = "c7bc7f73c2cb7d0368ed26f218ae1be65622c047b498f4aeeb69a4b08fc69308";
const DATA_TEXT_SIGNATURE_COUNT: usize = 4;
const TEXT_BOUNDARY_SIGNATURE_COUNT: usize = 3;
const TEXT_BOUNDARY_SIGNATURE_HASH: &str = "26c982486fa7eef5dadc0c4fbe4b7c57d6dcb1b7a0e20bb400cdf393001edf81";
const LIST_EXTREMA_COUNT: usize = 2;
const LIST_EXTREMA_HASH: &str = "4763157486dea7071afe15b1f8fddc8cd715ec7bfaafdab3db6921003e005242";
const T24_SIGNATURE_COUNT: usize = 7;
const T24_SIGNATURE_HASH: &str = "96b4bb7b0a4eb5bedb5e2206ce191f99b0afd4bd37828f48d500fedebe1367a2";
const STDLIB_BASE_ROW_COUNT_INTEGER_MIGRATION: usize = STDLIB_BASE_ROW_COUNT_MAP_LOOKUP_R1 - 1;
const STDLIB_BASE_LEDGER_SHA256_ROUNDING_R1: &str = "04ca5ebca75d9cd436421b21b0a6ec2e5e900e25546af22c1d40300ea61a6ed3";
const STDLIB_SIGNATURE_ROW_COUNT_CURRENT: usize =
    STDLIB_SIGNATURE_ROW_COUNT_BAR_R1 + DATA_TEXT_SIGNATURE_COUNT + SOURCE_SNAPSHOT_SIGNATURE_COUNT + DETERMINISTIC_RANDOM_SIGNATURE_COUNT + TEXT_BOUNDARY_SIGNATURE_COUNT + T24_SIGNATURE_COUNT + LIST_EXTREMA_COUNT + 4 - 1;
const DATA_TEXT_SIGNATURE_HASH: &str = "c9859e7ea904f6ebf5f9669e10224db1a3f0cffcb177bf02542ca997822b70e9";
const DETERMINISTIC_RANDOM_SIGNATURE_COUNT: usize = 6;
const DETERMINISTIC_RANDOM_SIGNATURE_HASH: &str = "03f15244166262d3ff946f250ea8005a2408686155bcd390a4401fdd34d8e0c9";

fn verify_stdlib_registry_totality_uncached() -> Result<(), WorkCostFailure> {
    let signatures = ddonirang_lang::stdlib::minimal_stdlib_sigs();
    let (logical_rows, other_rows): (Vec<_>, Vec<_>) = stdlib_signature_rows()
        .into_iter().partition(|(group, _)| *group == "logical_input_function_sigs");
    let logical_count = logical_rows.len();
    let logical_hash = hex::encode(Sha256::digest(signature_ledger_rows(logical_rows).as_bytes()));
    let (text_boundary_rows, other_rows): (Vec<_>, Vec<_>) = other_rows
        .into_iter().partition(|(group, _)| *group == "text_boundary_function_sigs");
    let text_boundary_count = text_boundary_rows.len();
    let text_boundary_hash = hex::encode(Sha256::digest(signature_ledger_rows(text_boundary_rows).as_bytes()));
    let (data_text_rows, other_rows): (Vec<_>, Vec<_>) = other_rows
        .into_iter().partition(|(group, _)| *group == "data_text_function_sigs");
    let data_text_count = data_text_rows.len();
    let data_text_hash = hex::encode(Sha256::digest(signature_ledger_rows(data_text_rows).as_bytes()));
    let (rng_rows, other_rows): (Vec<_>, Vec<_>) = other_rows
        .into_iter().partition(|(group, _)| *group == "deterministic_random_function_sigs");
    let rng_count = rng_rows.len();
    let rng_hash = hex::encode(Sha256::digest(signature_ledger_rows(rng_rows).as_bytes()));
    let (source_snapshot_rows, other_rows): (Vec<_>, Vec<_>) = other_rows
        .into_iter().partition(|(group, _)| *group == "source_snapshot_function_sigs");
    let source_snapshot_count = source_snapshot_rows.len();
    let source_snapshot_hash = hex::encode(Sha256::digest(signature_ledger_rows(source_snapshot_rows).as_bytes()));
    let (extrema_rows, other_rows): (Vec<_>, Vec<_>) = other_rows
        .into_iter().partition(|(group, _)| *group == "list_extrema_function_sigs");
    let extrema_count = extrema_rows.len();
    let extrema_hash = hex::encode(Sha256::digest(signature_ledger_rows(extrema_rows).as_bytes()));
    let (t24_rows, other_rows): (Vec<_>, Vec<_>) = other_rows
        .into_iter().partition(|(group, _)| *group == "t24_statistics_function_sigs");
    let t24_count = t24_rows.len();
    let t24_hash = hex::encode(Sha256::digest(signature_ledger_rows(t24_rows).as_bytes()));
    let (view_rows, base_rows): (Vec<_>, Vec<_>) = other_rows
        .into_iter().partition(|(group, _)| *group == "view_function_sigs");
    let (scalar_math_rows, base_rows): (Vec<_>, Vec<_>) = base_rows
        .into_iter().partition(|(group, _)| *group == "scalar_math_function_sigs");
    let scalar_math_count = scalar_math_rows.len();
    let scalar_math_hash = hex::encode(Sha256::digest(signature_ledger_rows(scalar_math_rows).as_bytes()));
    let base_count = base_rows.len();
    let (bar_rows, view_rows): (Vec<_>, Vec<_>) = view_rows.into_iter()
        .partition(|(_, sig)| sig.name == ddonirang_lang::stdlib::builtin_registry::표준보기_막대);
    let bar_count = bar_rows.len();
    let bar_hash = hex::encode(Sha256::digest(signature_ledger_rows(bar_rows).as_bytes()));
    let (segment_rows, view_rows): (Vec<_>, Vec<_>) = view_rows.into_iter()
        .partition(|(_, sig)| sig.name == ddonirang_lang::stdlib::builtin_registry::표준장면_선분);
    let segment_count = segment_rows.len();
    let segment_hash = hex::encode(Sha256::digest(signature_ledger_rows(segment_rows).as_bytes()));
    let (scatter_unit_rows, view_rows): (Vec<_>,Vec<_>) = view_rows.into_iter().partition(|(_,sig)|
        sig.name == ddonirang_lang::stdlib::builtin_registry::표준보기_흩어진점 && sig.params.contains(&"단위"));
    let scatter_unit_count=scatter_unit_rows.len();
    let scatter_unit_hash=hex::encode(Sha256::digest(signature_ledger_rows(scatter_unit_rows).as_bytes()));
    let (timeline_rows, view_rows): (Vec<_>,Vec<_>) = view_rows.into_iter().partition(|(_,sig)|
        sig.name == ddonirang_lang::stdlib::builtin_registry::표준보기_시간선);
    let timeline_count=timeline_rows.len();
    let timeline_hash=hex::encode(Sha256::digest(signature_ledger_rows(timeline_rows).as_bytes()));
    let view_count = view_rows.len();
    let space3_rows=view_rows.iter().filter(|(_,sig)|matches!(sig.name,"표준장면.면"|"표준장면.카메라"|"표준장면.입체")).cloned().collect::<Vec<_>>();
    let space3_count=space3_rows.len();
    let space3_hash=hex::encode(Sha256::digest(signature_ledger_rows(view_rows.clone()).as_bytes()));
    let view_rows=view_rows.into_iter().filter(|(_,sig)|!matches!(sig.name,"표준장면.면"|"표준장면.카메라"|"표준장면.입체")).collect::<Vec<_>>();
    let legacy_view_count=view_rows.len();
    let xy_rows=view_rows.iter().filter(|(_,sig)|sig.name!="표준장면.그림").cloned().collect::<Vec<_>>();
    let xy_count=xy_rows.len();
    let xy_hash=hex::encode(Sha256::digest(signature_ledger_rows(xy_rows).as_bytes()));
    let old_view_rows=view_rows.iter().filter(|(_,sig)|!matches!(sig.name,"표준보기.흩어진점"|"표준보기.좌표선"|"표준장면.그림")).cloned().collect::<Vec<_>>();
    let old_view_count=old_view_rows.len();
    let old_view_hash=hex::encode(Sha256::digest(signature_ledger_rows(old_view_rows).as_bytes()));
    let actual_hash = hex::encode(Sha256::digest(signature_ledger_rows(base_rows).as_bytes()));
    let view_hash = hex::encode(Sha256::digest(signature_ledger_rows(view_rows).as_bytes()));
    if signatures.len() != STDLIB_SIGNATURE_ROW_COUNT_CURRENT
        || extrema_count != LIST_EXTREMA_COUNT || extrema_hash != LIST_EXTREMA_HASH
        || t24_count != T24_SIGNATURE_COUNT || t24_hash != T24_SIGNATURE_HASH
        || text_boundary_count != TEXT_BOUNDARY_SIGNATURE_COUNT || text_boundary_hash != TEXT_BOUNDARY_SIGNATURE_HASH
        || data_text_count != DATA_TEXT_SIGNATURE_COUNT || data_text_hash != DATA_TEXT_SIGNATURE_HASH
        || rng_count != DETERMINISTIC_RANDOM_SIGNATURE_COUNT || rng_hash != DETERMINISTIC_RANDOM_SIGNATURE_HASH
        || source_snapshot_count != SOURCE_SNAPSHOT_SIGNATURE_COUNT
        || source_snapshot_hash != SOURCE_SNAPSHOT_SIGNATURE_HASH
        || bar_count != 1 || bar_hash != BAR_SIGNATURE_LEDGER_SHA256_R1
        || segment_count != 1 || segment_hash != SEGMENT_SIGNATURE_LEDGER_SHA256_R1
        || scatter_unit_count != 1 || scatter_unit_hash != SCATTER_DISPLAY_UNITS_LEDGER_SHA256
        || timeline_count != 1 || timeline_hash != TIMELINE_SIGNATURE_LEDGER_SHA256
        || scalar_math_count != SCALAR_MATH_SIGNATURE_ROW_COUNT_R1
        || scalar_math_hash != SCALAR_MATH_SIGNATURE_LEDGER_SHA256_R1
        || space3_count != 3 || space3_hash != VIEW_SIGNATURE_LEDGER_SHA256_SPACE3_R1
        || legacy_view_count != 17
        || base_count != STDLIB_BASE_ROW_COUNT_INTEGER_MIGRATION
        || view_count != 20
        || xy_count != 16
        || xy_hash != VIEW_SIGNATURE_LEDGER_SHA256_XY_R1
        || old_view_count != 14
        || old_view_hash != VIEW_SIGNATURE_LEDGER_SHA256_ALPHA3
        || actual_hash != STDLIB_BASE_LEDGER_SHA256_ROUNDING_R1
        || view_hash != VIEW_SIGNATURE_LEDGER_SHA256_STATIC_PNG_R1
        || logical_count != 4
        || logical_hash != LOGICAL_INPUT_SIGNATURE_LEDGER_SHA256_PRESSED_KEYS
    {
        return Err(WorkCostMeter::default().failure(
            E_WORK_COST_REGISTRY_MISSING_CANDIDATE,
            format!(
                "stdlib_signature_ledger:rows={}:base_sha256={}:view_sha256={}",
                signatures.len(),
                actual_hash,
                view_hash
            ),
            signatures.len() as u64,
            Some(STDLIB_SIGNATURE_ROW_COUNT_CURRENT as u64),
        ));
    }
    Ok(())
}

pub fn registered_stdlib_names() -> Result<BTreeSet<&'static str>, WorkCostFailure> {
    verify_stdlib_registry_totality()?;
    Ok(ddonirang_lang::stdlib::minimal_stdlib_sigs()
        .into_iter()
        .map(|sig| sig.name)
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltinWorkCostRule {
    pub visit_collection_arguments: bool,
    pub visit_canonical_utf8_arguments: bool,
    pub bigint_rational_operand_and_result_bytes: bool,
    pub solver_evaluation_counter: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltinWorkCostLedgerRow {
    pub group: &'static str,
    pub name: &'static str,
    pub canonical_name: &'static str,
    pub params: Vec<&'static str>,
    pub ret: &'static str,
    pub rule: BuiltinWorkCostRule,
}

use ddonirang_lang::stdlib::builtin_registry as builtin;

const UTF8_VISIT_BUILTINS: &[&str] = &[
    builtin::길이,
    builtin::글자수,
    builtin::코드점수,
    builtin::코드점들,
    builtin::대문자로바꾸기,
    builtin::소문자로바꾸기,
    builtin::다듬기,
    builtin::되풀이하기,
    builtin::포함하나,
    builtin::시작하나,
    builtin::끝나나,
    builtin::자르기,
    builtin::숫자로,
    builtin::글로,
    builtin::찾기,
    builtin::바꾸기,
    builtin::글바꾸기,
    builtin::글바꾸기_감탄,
    builtin::정규맞추기,
    builtin::정규찾기,
    builtin::정규캡처하기,
    builtin::정규이름캡처하기,
    builtin::정규바꾸기,
    builtin::정규나누기,
    builtin::입력키,
    builtin::입력키_질문,
    builtin::입력키_감탄,
    builtin::자료_열기,
    builtin::묶음값,
    builtin::채우기,
];

const BIGINT_RATIONAL_BUILTINS: &[&str] = &[builtin::나눔수, builtin::곱수, builtin::인수분해하기];

const MANUAL_COLLECTION_VISIT_BUILTINS: &[&str] = &[
    builtin::차림,
    builtin::목록,
    builtin::모음,
    builtin::짝맞춤,
    builtin::번째,
    builtin::차림_값,
    builtin::차림_바꾼값,
    builtin::길이,
    builtin::첫번째,
    builtin::마지막,
    builtin::추가,
    builtin::제거,
    builtin::정렬,
    builtin::거르기,
    builtin::변환,
    builtin::바꾸기,
    builtin::토막내기,
    builtin::들어있나,
    builtin::찾아보기,
    builtin::뒤집기,
    builtin::펼치기,
    builtin::각각돌며,
    builtin::합치기,
    builtin::붙이기,
    builtin::합계,
    builtin::평균,
    builtin::MIN,
    builtin::MAX,
    builtin::표본분산,
    builtin::표준편차,
    builtin::상관계수,
    builtin::표준편차셈수,
    builtin::상관계수셈수,
    builtin::짝자료통계,
    builtin::짝자료통계셈수,
    builtin::지니,
    builtin::분위수,
];

/// `eval_call`이 직접 소유하지만 public stdlib signature 표에는 아직 없는
/// 고정폭 scalar primitive. 이 목록 밖의 runtime 전용 primitive는 totality
/// source checker가 실패해야 한다.
pub const RUNTIME_ONLY_BUILTINS: &[&str] = &[builtin::셈수, builtin::있는가, builtin::없는가];

const SOLVER_BUILTINS: &[&str] = &[
    builtin::수치해_이분법,
    builtin::다항식_풀기,
    builtin::선형부등식_풀기,
    builtin::방정식풀기,
    builtin::해찾기,
    builtin::풀기,
    builtin::증명하기,
    builtin::반례찾기,
    builtin::이음관계_풀기,
    builtin::이음관계_풀고범위위반목록,
    builtin::이음관계_풀고범위검사,
    builtin::이음관계_풀고범위행목록,
    builtin::이음관계_풀고범위보고서,
    builtin::이음관계_풀고범위문자표,
    builtin::이음관계_풀고범위스위트,
    builtin::이음관계_풀고범위케이스,
    builtin::이음관계_풀고범위실행상세문자표,
    builtin::이음관계_풀고범위실행요약,
    builtin::이음관계_풀고범위실행판정,
];

fn signature_has_collection_surface(sig: &ddonirang_lang::stdlib::FunctionSig) -> bool {
    const TOKENS: &[&str] = &[
        "차림",
        "목록",
        "모음",
        "짝맞춤",
        "묶음",
        "흐름",
        "이력",
        "격자",
        "조각",
        "행",
        "열쇠",
        "요소들",
        "값들",
        "관계",
        "수식",
    ];
    sig.params
        .iter()
        .chain(std::iter::once(&sig.ret))
        .any(|surface| TOKENS.iter().any(|token| surface.contains(token)))
}

/// V1과 알파2 확장에 봉인된 signature row 각각의 규칙을 반환한다. signature ledger
/// hash가 달라지면 이 함수보다 먼저 totality gate가 실패하므로 새 primitive가
/// dispatch-only 규칙으로 자동 유입되지 않는다.
fn builtin_work_cost_rule_unchecked(canonical_name: &str) -> Option<BuiltinWorkCostRule> {
    let signatures = ddonirang_lang::stdlib::minimal_stdlib_sigs();
    let matching = signatures
        .iter()
        .filter(|sig| ddonirang_lang::stdlib::canonicalize_stdlib_alias(sig.name) == canonical_name)
        .collect::<Vec<_>>();
    if matching.is_empty() && !RUNTIME_ONLY_BUILTINS.contains(&canonical_name) {
        return None;
    }
    let visit_collection_arguments = canonical_name == "찾기" || matching
        .iter()
        .any(|sig| signature_has_collection_surface(sig))
        && !MANUAL_COLLECTION_VISIT_BUILTINS.contains(&canonical_name);
    let visit_canonical_utf8_arguments = UTF8_VISIT_BUILTINS.contains(&canonical_name);
    let bigint_rational_operand_and_result_bytes =
        BIGINT_RATIONAL_BUILTINS.contains(&canonical_name);
    let solver_evaluation_counter = SOLVER_BUILTINS.contains(&canonical_name);
    Some(BuiltinWorkCostRule {
        visit_collection_arguments,
        visit_canonical_utf8_arguments,
        bigint_rational_operand_and_result_bytes,
        solver_evaluation_counter,
    })
}

pub fn builtin_work_cost_ledger() -> Result<Vec<BuiltinWorkCostLedgerRow>, WorkCostFailure> {
    verify_stdlib_registry_totality()?;
    stdlib_signature_rows()
        .into_iter()
        .map(|(group, signature)| {
            let canonical_name = ddonirang_lang::stdlib::canonicalize_stdlib_alias(signature.name);
            let rule = builtin_work_cost_rule_unchecked(canonical_name).ok_or_else(|| {
                WorkCostMeter::default().registry_missing(format!(
                    "stdlib_signature:{group}|{}|{}|{}",
                    signature.name,
                    signature.params.join(","),
                    signature.ret
                ))
            })?;
            Ok(BuiltinWorkCostLedgerRow {
                group,
                name: signature.name,
                canonical_name,
                params: signature.params.to_vec(),
                ret: signature.ret,
                rule,
            })
        })
        .collect()
}

pub fn builtin_work_cost_rule(
    canonical_name: &str,
) -> Result<Option<BuiltinWorkCostRule>, WorkCostFailure> {
    verify_stdlib_registry_totality()?;
    // Only immutable, sealed registry names enter this table. Unknown names
    // are never inserted, and admission still runs before reading the table.
    static RULES: OnceLock<Result<BTreeMap<&'static str, BuiltinWorkCostRule>, WorkCostFailure>> =
        OnceLock::new();
    let rules = RULES.get_or_init(|| {
        ddonirang_lang::stdlib::minimal_stdlib_sigs().into_iter()
            .map(|sig| ddonirang_lang::stdlib::canonicalize_stdlib_alias(sig.name))
            .chain(RUNTIME_ONLY_BUILTINS.iter().copied())
            .map(|name| {
                let rule = builtin_work_cost_rule_unchecked(name).ok_or_else(|| {
                    WorkCostMeter::default().registry_missing(format!("runtime_builtin:{name}"))
                })?;
                Ok((name, rule))
            })
            .collect()
    });
    rules.as_ref().map(|rules| rules.get(canonical_name).copied()).map_err(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_primitive_preflight_uses_work_not_component_width() {
        let meter = WorkCostMeter::default();
        let limit = StandardResourceLimitsV1::CANDIDATE.slice_work_cost;
        assert!(meter.preflight_exact_primitive_work(limit).is_ok());
        let failure = meter.preflight_exact_primitive_work(limit + 1).unwrap_err();
        assert_eq!(failure.code, E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE);
        assert_eq!(failure.resource, "exact_rational_primitive_work");
        assert_eq!(failure.limit, Some(limit));
    }

    #[test]
    fn a_new_slice_renews_all_four_budgets_without_resetting_cumulative_limits() {
        let limits = StandardResourceLimitsV1 {
            slice_committed_madi: 2,
            slice_work_cost: 2,
            slice_solver_evaluations: 2,
            slice_external_events: 2,
            created_identities: 1,
            ..StandardResourceLimitsV1::CANDIDATE
        };
        let mut meter = WorkCostMeter::new(limits);
        meter.note_created_identity().unwrap();
        let mut budget = WorkSliceBudget::begin(&meter);
        let counters: [fn(&mut WorkCostMeter) -> Result<(), WorkCostFailure>; 4] = [
            WorkCostMeter::note_committed_madi,
            WorkCostMeter::charge_dispatch,
            |meter| meter.charge_solver_evaluations(1),
            |meter| meter.note_external_events(1),
        ];
        for count in counters {
            count(&mut meter).unwrap();
            assert!(!budget.reached(&meter));
            count(&mut meter).unwrap();
            assert!(budget.reached(&meter));
            let receipt = meter.receipt();
            budget = WorkSliceBudget::begin(&meter);
            assert!(!budget.reached(&meter));
            assert_eq!(meter.receipt(), receipt);
            assert!(meter.note_created_identity().is_err());
        }
    }

    #[test]
    fn stdlib_registry_cache_preserves_exact_verification_result() {
        let expected = verify_stdlib_registry_totality_uncached();
        assert!(expected.is_ok());
        for _ in 0..8 {
            assert_eq!(verify_stdlib_registry_totality(), expected);
        }
        // Admission still owns each callable's identity; successful seal
        // verification must not turn an unknown callable into a builtin.
        assert_eq!(builtin_work_cost_rule("없는_내장_함수").unwrap(), None);
    }

    #[test]
    fn builtin_rule_cache_matches_every_uncached_registry_rule() {
        for name in ddonirang_lang::stdlib::minimal_stdlib_sigs().into_iter()
            .map(|sig| ddonirang_lang::stdlib::canonicalize_stdlib_alias(sig.name))
            .chain(RUNTIME_ONLY_BUILTINS.iter().copied())
            .chain(["없는_내장_함수", "갈라놓기", ""])
        {
            let expected = builtin_work_cost_rule_unchecked(name);
            assert_eq!(builtin_work_cost_rule(name).unwrap(), expected, "{name}");
            assert_eq!(builtin_work_cost_rule(name).unwrap(), expected, "{name}");
        }
    }

    fn eval_call_static_dispatch_names() -> BTreeSet<String> {
        let source = include_str!("ddn_runtime/builtin_calls.rs");
        let start = source
            .find("    pub(super) fn eval_call(")
            .expect("eval_call source boundary");
        let end = source
            .rfind("\n}\n")
            .expect("eval_call source end boundary");
        let names_by_key = builtin::SPELLINGS_BY_KEY.iter().copied().collect::<BTreeMap<_, _>>();
        let mut names = BTreeSet::new();
        let mut arm_head = String::new();
        for line in source[start..end].lines() {
            // Dispatch arm heads are at these levels before and after rustfmt.
            let indentation = line.len() - line.trim_start().len();
            if indentation != 12 && indentation != 16 {
                continue;
            }
            let trimmed = line.trim_start();
            if !trimmed.starts_with("builtin::") && !trimmed.starts_with('|')
                && !trimmed.starts_with('"')
            {
                arm_head.clear();
                continue;
            }
            arm_head.push(' ');
            arm_head.push_str(trimmed);
            let Some((pattern, _)) = arm_head.split_once("=>") else {
                continue;
            };
            for part in pattern.split('|') {
                let pattern = part.split_once(" if ").map_or(part, |(pattern, _)| pattern);
                let key = pattern.trim().strip_prefix("builtin::")
                    .expect("eval_call arm must use the shared builtin registry");
                let name = names_by_key.get(key).expect("registered builtin key");
                names.insert((*name).to_owned());
            }
            arm_head.clear();
        }
        names
    }

    #[test]
    fn standard_candidate_constants_match_rd186_owner_binding() {
        let limits = StandardResourceLimitsV1::CANDIDATE;
        assert_eq!(limits.slice_committed_madi, 100_000);
        assert_eq!(limits.slice_work_cost, 100_000_000);
        assert_eq!(limits.slice_solver_evaluations, 1_000_000);
        assert_eq!(limits.slice_external_events, 100_000);
        assert_eq!(limits.call_depth, 512);
        assert_eq!(limits.created_identities, 100_000);
        assert_eq!(limits.public_observation_samples, 2_000_000);
        assert_eq!(limits.sealed_input_bytes, 67_108_864);
        assert_eq!(limits.result_artifact_bytes, 268_435_456);
        assert_eq!(limits.replay_capsule_bytes, 268_435_456);
    }

    #[test]
    fn slice_counters_are_measured_but_not_enforced() {
        let mut meter = WorkCostMeter::new(StandardResourceLimitsV1 {
            slice_committed_madi: 0,
            slice_work_cost: 0,
            slice_solver_evaluations: 0,
            slice_external_events: 0,
            ..StandardResourceLimitsV1::CANDIDATE
        });
        meter.charge_dispatch().unwrap();
        meter.charge_solver_evaluations(1).unwrap();
        meter.note_external_events(1).unwrap();
        meter.note_committed_madi().unwrap();
        let receipt = meter.receipt();
        assert_eq!(receipt.counters.work_cost, 1);
        assert!(!receipt.slice_limits_enforced);
        assert!(!receipt.continuation_present);
        assert!(!receipt.rd206_resource_capability);
    }

    #[test]
    fn admitted_slice_receipt_marks_only_valid_execution_and_resets_for_new_run() {
        let mut meter = WorkCostMeter::default();
        let budget = WorkSliceBudget::begin(&meter);
        assert!(!meter.receipt().slice_limits_enforced);
        meter.admit_work_slice(&budget).unwrap();
        assert!(meter.receipt().slice_limits_enforced);
        meter.charge_dispatch().unwrap();
        meter.reset_for_new_run();
        assert!(!meter.receipt().slice_limits_enforced);
        assert_eq!(meter.receipt().counters.work_cost, 0);
        let mut refused = WorkCostMeter::new(StandardResourceLimitsV1 {
            slice_work_cost: 0, ..StandardResourceLimitsV1::CANDIDATE
        });
        let invalid = WorkSliceBudget::begin(&refused);
        assert!(refused.admit_work_slice(&invalid).is_err());
        assert!(!refused.receipt().slice_limits_enforced);
    }

    #[test]
    fn repeated_visits_charge_each_visit() {
        let mut meter = WorkCostMeter::default();
        meter.charge_element_visits(3).unwrap();
        meter.charge_element_visits(3).unwrap();
        meter.charge_canonical_utf8_bytes("가").unwrap();
        meter.charge_canonical_utf8_bytes("가").unwrap();
        assert_eq!(meter.receipt().counters.work_cost, 12);
        assert_eq!(meter.receipt().counters.collection_tensor_element_visits, 6);
        assert_eq!(meter.receipt().counters.canonical_utf8_byte_visits, 6);
    }

    #[test]
    fn cumulative_limit_is_fail_closed_at_boundary_plus_one() {
        let mut meter = WorkCostMeter::new(StandardResourceLimitsV1 {
            created_identities: 1,
            ..StandardResourceLimitsV1::CANDIDATE
        });
        meter.note_created_identity().unwrap();
        let before = meter.receipt();
        let failure = meter.note_created_identity().unwrap_err();
        assert_eq!(failure.code, E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE);
        assert_eq!(failure.resource, "created_identities");
        assert_eq!(failure.actual, 2);
        assert_eq!(failure.receipt.counters.created_identities, 1);
        assert_eq!(meter.receipt(), before);
    }

    #[test]
    fn call_depth_nested_boundary_and_unwind_are_exact() {
        let mut meter = WorkCostMeter::new(StandardResourceLimitsV1 {
            call_depth: 2,
            ..StandardResourceLimitsV1::CANDIDATE
        });
        meter.enter_call().unwrap();
        meter.enter_call().unwrap();
        let failure = meter.enter_call().unwrap_err();
        assert_eq!(failure.actual, 3);
        assert_eq!(meter.receipt().counters.call_depth_current, 2);
        meter.exit_call();
        meter.exit_call();
        assert_eq!(meter.receipt().counters.call_depth_current, 0);
        assert_eq!(meter.receipt().counters.call_depth_peak, 2);
    }

    #[test]
    fn bigint_signed_magnitude_charges_operands_and_result() {
        let minus_one = BigInt::from(-1);
        let zero = BigInt::from(0);
        let result = BigInt::from(256);
        let mut meter = WorkCostMeter::default();
        meter
            .charge_bigint_rational_primitive(&[&minus_one, &zero], &[&result])
            .unwrap();
        // num-bigint canonical magnitude는 0도 한 바이트다.
        // -1: sign+1, 0: sign+1, 256: sign+2
        assert_eq!(
            meter
                .receipt()
                .counters
                .bigint_rational_signed_magnitude_byte_visits,
            7
        );
        assert_eq!(meter.receipt().counters.work_cost, 7);
    }

    #[test]
    fn stdlib_signature_ledger_is_exact_and_total() {
        verify_stdlib_registry_totality().unwrap();
        assert_eq!(
            ddonirang_lang::stdlib::minimal_stdlib_sigs().len(),
            STDLIB_SIGNATURE_ROW_COUNT_CURRENT
        );
        assert_eq!(
            hex::encode(Sha256::digest(signature_ledger_rows(stdlib_signature_rows()
                .into_iter().filter(|(group, _)| !matches!(*group, "view_function_sigs" | "logical_input_function_sigs" | "scalar_math_function_sigs" | "data_text_function_sigs" | "deterministic_random_function_sigs" | "source_snapshot_function_sigs" | "text_boundary_function_sigs" | "t24_statistics_function_sigs" | "list_extrema_function_sigs")).collect()).as_bytes())),
            STDLIB_BASE_LEDGER_SHA256_ROUNDING_R1
        );
        // RD-520 composition and Owner-approved Alpha2 event query; V1 unchanged.
        // RD-520 adds 겹 and 곁 to the existing registry; the V1 base seal stays fixed.
        // Approved B1 조작단계 adds one distinct callable; base/Alpha seals stay fixed.
        let names = registered_stdlib_names().unwrap();
        let before_f17_and_bar = names.iter().filter(|name| !matches!(**name, builtin::표준보기_막대 | builtin::표준장면_선분 | builtin::표준보기_시간선)).count();
        // The two list overloads reuse the numeric MIN and MAX names.
        // Count the distinct registered names, independently of signature rows.
        assert_eq!(before_f17_and_bar, 309);
        for sig in ddonirang_lang::stdlib::list_extrema_function_sigs() {
            assert!(ddonirang_lang::stdlib::scalar_math_function_sigs()
                .iter().any(|scalar| scalar.name == sig.name));
        }
        assert!(names.contains(builtin::표준보기_막대));
        for sig in ddonirang_lang::stdlib::scalar_math_function_sigs() {
            assert!(names.contains(sig.name));
        }
        for removed in ["abs", "min", "max", "clamp", "sqrt", "sin", "cos", "tan",
            "asin", "acos", "atan", "atan2", "powi", "정수거듭제곱", "찾기?", "큰바른수", "bigint", "big_int"]
        {
            assert_eq!(builtin_work_cost_rule(removed).unwrap(), None);
        }
        for sig in ddonirang_lang::stdlib::minimal_stdlib_sigs() {
            let canonical = ddonirang_lang::stdlib::canonicalize_stdlib_alias(sig.name);
            assert!(
                builtin_work_cost_rule(canonical).unwrap().is_some(),
                "missing builtin WorkCostV1 row: {}",
                sig.name
            );
        }
        for name in RUNTIME_ONLY_BUILTINS {
            assert!(
                builtin_work_cost_rule(name).unwrap().is_some(),
                "missing runtime-only WorkCostV1 row: {name}"
            );
        }
    }

    #[test]
    fn every_static_runtime_dispatch_arm_has_a_work_cost_rule() {
        let dispatch_names = eval_call_static_dispatch_names();
        // The current dispatch ledger removes only the old lookup spelling.
        assert!(!dispatch_names.contains("찾기?"));
        assert!(!dispatch_names.contains("큰바른수"));
        let alpha2_names = ["표준장면.원", "표준장면.다각형", "표준장면.글", "표준장면.평면", "표준보기.장면", "표준보기.결과표", "표준보개.으뜸", "표준보개.겹", "표준보개.곁", "표준보개.돋", "표준보개.짜임", "입력사상.사건들"];
        for name in alpha2_names {
            assert!(dispatch_names.contains(name), "missing approved Alpha2 function: {name}");
        }
        let alpha3_names = ["입력사상.알림결속", "표준시간.고정마디", "표준시간.상대마디"];
        for name in alpha3_names { assert!(dispatch_names.contains(name)); }
        // F17 adds one dispatch spelling. The scatter overload reuses its existing
        // spelling, and the timeline runs through the authored-view path.
        let f17_segment = builtin::표준장면_선분;
        assert!(dispatch_names.contains(f17_segment));
        let text_boundary_names = [builtin::글자수, builtin::코드점수, builtin::코드점들];
        assert_eq!(text_boundary_names.len(), TEXT_BOUNDARY_SIGNATURE_COUNT);
        for name in text_boundary_names {
            assert!(dispatch_names.contains(name));
        }
        // The required-value entry was added by adedec27. T24 has seven
        // individually sealed public entries, without changing the base seal.
        let required_value = builtin::짝맞춤_필수값;
        assert!(dispatch_names.contains(required_value));
        let t24_names = ddonirang_lang::stdlib::t24_statistics_function_sigs().into_iter()
            .map(|sig| sig.name).collect::<BTreeSet<_>>();
        assert_eq!(t24_names.len(), T24_SIGNATURE_COUNT);
        for name in &t24_names { assert!(dispatch_names.contains(*name)); }
        assert!(dispatch_names.contains(builtin::누른키들));
        let base_count = dispatch_names.iter().filter(|name| {
            name.as_str() != f17_segment && name.as_str() != required_value
                && name.as_str() != builtin::누른키들
                && !t24_names.contains(name.as_str())
                && !alpha2_names.contains(&name.as_str())
                && !alpha3_names.contains(&name.as_str())
                && !text_boundary_names.contains(&name.as_str())
        }).count();
        assert_eq!(base_count, 236 + DATA_TEXT_SIGNATURE_COUNT + DETERMINISTIC_RANDOM_SIGNATURE_COUNT, "current eval_call base dispatch ledger drift");
        assert_eq!(dispatch_names.len(), 252 + DATA_TEXT_SIGNATURE_COUNT + DETERMINISTIC_RANDOM_SIGNATURE_COUNT + TEXT_BOUNDARY_SIGNATURE_COUNT + T24_SIGNATURE_COUNT + 2, "current eval_call dispatch ledger drift");
        let missing = dispatch_names
            .into_iter()
            .filter_map(|name| {
                let canonical = ddonirang_lang::stdlib::canonicalize_stdlib_alias(&name);
                builtin_work_cost_rule(canonical)
                    .unwrap()
                    .is_none()
                    .then_some(format!("{name} (canonical: {canonical})"))
            })
            .collect::<Vec<_>>();
        assert!(
            missing.is_empty(),
            "missing runtime dispatch WorkCostV1 rows: {missing:?}"
        );
    }

    #[test]
    fn every_stdlib_overload_row_has_an_exact_cost_ledger_entry() {
        let ledger = builtin_work_cost_ledger().expect("sealed stdlib ledger");
        assert_eq!(ledger.len(), STDLIB_SIGNATURE_ROW_COUNT_CURRENT);
        assert!(ledger.iter().all(|row| !row.group.is_empty()));
        assert!(ledger.iter().all(|row| !row.name.is_empty()));
        assert!(ledger.iter().all(|row| !row.canonical_name.is_empty()));
        let identities = ledger
            .iter()
            .map(|row| {
                format!(
                    "{}|{}|{}|{}",
                    row.group,
                    row.name,
                    row.params.join(","),
                    row.ret
                )
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(identities.len(), STDLIB_SIGNATURE_ROW_COUNT_CURRENT);
    }

    #[test]
    fn host_preflight_is_distinct_from_semantic_limit_failure() {
        let meter = WorkCostMeter::default();
        let failure = meter.host_preflight_rejected("host_alloc_probe");
        assert_eq!(
            failure.code,
            E_STANDARD_RESOURCE_PREFLIGHT_REJECTED_CANDIDATE
        );
        assert_eq!(failure.limit, None);
    }

    #[test]
    fn artifact_byte_limits_reject_boundary_plus_one_without_counter_mutation() {
        let mut meter = WorkCostMeter::new(StandardResourceLimitsV1 {
            sealed_input_bytes: 1,
            result_artifact_bytes: 1,
            replay_capsule_bytes: 1,
            ..StandardResourceLimitsV1::CANDIDATE
        });
        meter.set_sealed_input_bytes(1).unwrap();
        meter.set_result_artifact_bytes(1).unwrap();
        meter.set_replay_capsule_bytes(1).unwrap();
        let before = meter.receipt();
        for failure in [
            meter.set_sealed_input_bytes(2).unwrap_err(),
            meter.set_result_artifact_bytes(2).unwrap_err(),
            meter.set_replay_capsule_bytes(2).unwrap_err(),
        ] {
            assert_eq!(failure.code, E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE);
            assert_eq!(failure.actual, 2);
            assert_eq!(failure.limit, Some(1));
        }
        assert_eq!(meter.receipt(), before);
    }

    #[test]
    fn component_charge_is_atomic_when_total_work_overflows() {
        let mut meter = WorkCostMeter::default();
        meter.counters.work_cost = u64::MAX;
        let before = meter.receipt();
        let failure = meter.charge_dispatch().unwrap_err();
        assert_eq!(failure.code, E_WORK_COST_OVERFLOW_CANDIDATE);
        assert_eq!(failure.resource, "base_dispatch");
        assert_eq!(meter.receipt(), before);
    }
}
