//! Candidate fixed logical work for an exact GCD. The cursor advances only
//! at charged deterministic boundaries. Product budget/receipt ownership is
//! supplied by the execution meter; this module alone does not publish state.
use num_bigint::{BigInt, BigUint, Sign};
use num_rational::BigRational;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;

pub const NUMERIC_MEMORY_LIMIT: u64 = 64 * 1024 * 1024;
const SCHEMA: &str = "ddn.exact.stein_gcd.v2";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExactWorkError { MemoryLimit, HostMemory, WorkLimit, Overflow, DivisionByZero, InvalidCheckpoint }
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Progress { Pending, Done(BigUint) }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum GcdSide { Left, Right }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum GcdPhase { Inspect, Compare, Shift, Subtract, Trim, RestoreZeros, RestoreDigits, RestoreCarry, ScanResult, Done }

/// The operands remain canonical except inside a shift or subtraction.
/// The original common power of two is restored only after the GCD is known.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteinGcd {
    left: Vec<u8>,
    right: Vec<u8>,
    result: Vec<u8>,
    left_limit: usize,
    right_limit: usize,
    common_twos: usize,
    position: usize,
    side: GcdSide,
    shift_both: bool,
    carry: u8,
    comparison: i8,
    partial_credit: u8,
    phase: GcdPhase,
    work: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteinCheckpoint {
    schema: String,
    input_sha256: String,
    cost_table_sha256: String,
    cursor: SteinGcd,
    record_sha256: String,
}

fn magnitude(value: &BigUint) -> u64 { value.bits().div_ceil(8) }
fn sum(values: &[u64]) -> Result<u64, ExactWorkError> {
    values.iter().try_fold(0u64, |total, value| total.checked_add(*value).ok_or(ExactWorkError::Overflow))
}

impl SteinGcd {
    pub fn new(left: BigUint, right: BigUint) -> Result<Self, ExactWorkError> {
        let n = magnitude(&left);
        let m = magnitude(&right);
        Self::reservation(n, m)?;
        let mut result = Vec::new();
        result.try_reserve_exact(Self::result_capacity(n, m) as usize).map_err(|_| ExactWorkError::HostMemory)?;
        Ok(Self {
            left: if n == 0 { Vec::new() } else { left.to_bytes_le() },
            right: if m == 0 { Vec::new() } else { right.to_bytes_le() },
            result, left_limit: n as usize, right_limit: m as usize, common_twos: 0,
            position: 0, side: GcdSide::Left, shift_both: false, carry: 0,
            comparison: 0, partial_credit: 0, phase: GcdPhase::Inspect, work: 0,
        })
    }

    fn result_capacity(n: u64, m: u64) -> u64 {
        if n == 0 || m == 0 { n.max(m) } else { n.min(m) }
    }

    fn reservation(n: u64, m: u64) -> Result<u64, ExactWorkError> {
        let width = Self::result_capacity(n, m);
        let bytes = sum(&[16,16,32,16,16,n,m,width,width])?;
        if bytes > NUMERIC_MEMORY_LIMIT { return Err(ExactWorkError::MemoryLimit); }
        Ok(bytes)
    }

    pub fn reserved_bytes(&self) -> u64 {
        Self::reservation(self.left_limit as u64, self.right_limit as u64)
            .expect("a validated GCD reservation")
    }

    pub fn work(&self) -> u64 { self.work }

    pub fn next_work_batch(&self) -> u64 {
        let steps = match self.phase {
            GcdPhase::Compare | GcdPhase::Shift => self.position,
            GcdPhase::Subtract => self.current().len() - self.position,
            GcdPhase::RestoreZeros => (self.common_twos / 8 - self.result.len()).max(1),
            GcdPhase::RestoreDigits => (self.current().len() - self.position).max(1),
            GcdPhase::ScanResult => (self.result.len() - self.position).max(1),
            GcdPhase::Done => return 0,
            _ => 1,
        };
        steps as u64 * u64::from(self.step_cost()) - u64::from(self.partial_credit)
    }

    fn current(&self) -> &Vec<u8> {
        match self.side { GcdSide::Left => &self.left, GcdSide::Right => &self.right }
    }

    fn current_mut(&mut self) -> &mut Vec<u8> {
        match self.side { GcdSide::Left => &mut self.left, GcdSide::Right => &mut self.right }
    }

    fn operands_mut(&mut self) -> (&mut Vec<u8>, &Vec<u8>) {
        match self.side { GcdSide::Left => (&mut self.left, &self.right), GcdSide::Right => (&mut self.right, &self.left) }
    }

    fn begin_shift(&mut self, side: GcdSide, both: bool) {
        self.side = side;
        self.shift_both = both;
        self.position = self.current().len();
        self.carry = 0;
        self.phase = GcdPhase::Shift;
    }

    fn begin_restore(&mut self, side: GcdSide) {
        self.side = side;
        self.position = 0;
        self.carry = 0;
        self.comparison = 0;
        self.phase = GcdPhase::RestoreZeros;
    }

    fn step_cost(&self) -> u8 {
        match self.phase {
            GcdPhase::Inspect | GcdPhase::Compare | GcdPhase::Shift | GcdPhase::RestoreDigits => 2,
            GcdPhase::Subtract => 3,
            _ => 1,
        }
    }

    fn step(&mut self) -> Result<(), ExactWorkError> {
        match self.phase {
            GcdPhase::Inspect => {
                match (self.left.first(), self.right.first()) {
                    (None, _) => self.begin_restore(GcdSide::Right),
                    (_, None) => self.begin_restore(GcdSide::Left),
                    (Some(left), Some(right)) => match (left & 1 == 0, right & 1 == 0) {
                        (true, true) => {
                            self.common_twos = self.common_twos.checked_add(1).ok_or(ExactWorkError::Overflow)?;
                            self.begin_shift(GcdSide::Left, true);
                        }
                        (true, false) => self.begin_shift(GcdSide::Left, false),
                        (false, true) => self.begin_shift(GcdSide::Right, false),
                        (false, false) => {
                            self.position = self.left.len().max(self.right.len());
                            self.comparison = 0;
                            self.phase = GcdPhase::Compare;
                        }
                    }
                }
            }
            GcdPhase::Compare => {
                self.position -= 1;
                let a = self.left.get(self.position).copied().unwrap_or(0);
                let b = self.right.get(self.position).copied().unwrap_or(0);
                if self.comparison == 0 {
                    self.comparison = match a.cmp(&b) { Ordering::Less => -1, Ordering::Equal => 0, Ordering::Greater => 1 };
                }
                if self.position == 0 {
                    match self.comparison {
                        0 => self.begin_restore(GcdSide::Left),
                        order => {
                            self.side = if order > 0 { GcdSide::Left } else { GcdSide::Right };
                            self.carry = 0;
                            self.comparison = 0;
                            self.phase = GcdPhase::Subtract;
                        }
                    }
                }
            }
            GcdPhase::Shift => {
                self.position -= 1;
                let position = self.position;
                let carry = self.carry;
                let byte = &mut self.current_mut()[position];
                let next = *byte & 1;
                *byte = (*byte >> 1) | (carry << 7);
                self.carry = next;
                if self.position == 0 {
                    if self.carry != 0 { return Err(ExactWorkError::InvalidCheckpoint); }
                    self.phase = GcdPhase::Trim;
                }
            }
            GcdPhase::Subtract => {
                let position = self.position;
                let carry = self.carry;
                let (large, small) = self.operands_mut();
                let value = i16::from(large[position]) - i16::from(small.get(position).copied().unwrap_or(0)) - i16::from(carry);
                large[position] = value as u8;
                let finished = position + 1 == large.len();
                self.carry = u8::from(value < 0);
                self.position += 1;
                if finished {
                    if self.carry != 0 { return Err(ExactWorkError::InvalidCheckpoint); }
                    self.position = 0;
                    self.phase = GcdPhase::Trim;
                }
            }
            GcdPhase::Trim => {
                if self.current().last() == Some(&0) { self.current_mut().pop(); }
                else if self.shift_both {
                    if self.right.is_empty() { return Err(ExactWorkError::InvalidCheckpoint); }
                    self.begin_shift(GcdSide::Right, false);
                }
                else {
                    self.position = 0;
                    self.phase = GcdPhase::Inspect;
                }
            }
            GcdPhase::RestoreZeros => {
                if self.result.len() < self.common_twos / 8 { self.result.push(0); }
                if self.result.len() == self.common_twos / 8 { self.phase = GcdPhase::RestoreDigits; }
            }
            GcdPhase::RestoreDigits => {
                if self.position < self.current().len() {
                    let shift = self.common_twos % 8;
                    let value = (u16::from(self.current()[self.position]) << shift) | u16::from(self.carry);
                    self.result.push(value as u8);
                    self.carry = (value >> 8) as u8;
                    self.position += 1;
                }
                if self.position == self.current().len() { self.phase = GcdPhase::RestoreCarry; }
            }
            GcdPhase::RestoreCarry => {
                if self.carry != 0 {
                    if self.result.len() == Self::result_capacity(self.left_limit as u64, self.right_limit as u64) as usize {
                        return Err(ExactWorkError::InvalidCheckpoint);
                    }
                    self.result.push(self.carry);
                }
                self.carry = 0;
                self.position = 0;
                self.phase = GcdPhase::ScanResult;
            }
            GcdPhase::ScanResult => {
                if self.position < self.result.len() { self.position += 1; }
                if self.position == self.result.len() { self.phase = GcdPhase::Done; }
            }
            GcdPhase::Done => unreachable!("completed GCD has no next step"),
        }
        Ok(())
    }

    pub fn advance(&mut self, slice_work: u64, total_limit: u64) -> Result<Progress, ExactWorkError> {
        let mut remaining = slice_work;
        while self.phase != GcdPhase::Done {
            if remaining == 0 { return Ok(Progress::Pending); }
            let next = self.work.checked_add(1).ok_or(ExactWorkError::Overflow)?;
            if next > total_limit { return Err(ExactWorkError::WorkLimit); }
            self.work = next;
            remaining -= 1;
            self.partial_credit += 1;
            if self.partial_credit == self.step_cost() {
                self.partial_credit = 0;
                self.step()?;
            }
        }
        Ok(Progress::Done(BigUint::from_bytes_le(&self.result)))
    }

    pub fn checkpoint(&self, input_sha256: &str, cost_table_sha256: &str) -> Result<SteinCheckpoint, ExactWorkError> {
        let mut record = SteinCheckpoint { schema: SCHEMA.into(), input_sha256: input_sha256.into(),
            cost_table_sha256: cost_table_sha256.into(), cursor: self.clone(), record_sha256: String::new() };
        record.record_sha256 = record.calculate_hash()?;
        Ok(record)
    }

    fn valid_position(&self) -> bool {
        let maximum = Self::result_capacity(self.left_limit as u64, self.right_limit as u64) as usize;
        let canonical = self.left.last() != Some(&0) && self.right.last() != Some(&0);
        if self.left.len() > self.left_limit || self.right.len() > self.right_limit || self.result.len() > maximum
            || self.common_twos > self.left_limit.min(self.right_limit) * 8
            || self.partial_credit >= self.step_cost() || !(-1..=1).contains(&self.comparison) { return false; }
        let no_result = self.result.is_empty();
        let restore_width = self.common_twos / 8 + self.current().len();
        match self.phase {
            GcdPhase::Inspect => canonical && no_result && self.position == 0 && !self.shift_both && self.carry == 0 && self.comparison == 0,
            GcdPhase::Compare => canonical && no_result && !self.shift_both && self.carry == 0
                && (1..=self.left.len().max(self.right.len())).contains(&self.position),
            GcdPhase::Shift => no_result && self.carry <= 1 && self.comparison == 0
                && (1..=self.current().len()).contains(&self.position)
                && (!self.shift_both || self.side == GcdSide::Left),
            GcdPhase::Subtract => no_result && !self.shift_both && self.carry <= 1 && self.comparison == 0
                && self.position < self.current().len(),
            GcdPhase::Trim => no_result && self.position == 0 && self.carry == 0
                && (!self.shift_both || (self.side == GcdSide::Left && !self.right.is_empty())),
            GcdPhase::RestoreZeros => canonical && self.position == 0 && self.carry == 0
                && restore_width <= maximum && self.result.len() <= self.common_twos / 8,
            GcdPhase::RestoreDigits => canonical && self.position <= self.current().len() && restore_width <= maximum
                && self.result.len() == self.common_twos / 8 + self.position
                && u16::from(self.carry) < (1u16 << (self.common_twos % 8)),
            GcdPhase::RestoreCarry => canonical && self.position == self.current().len() && self.result.len() == restore_width
                && restore_width + usize::from(self.carry != 0) <= maximum,
            GcdPhase::ScanResult => canonical && self.carry == 0 && self.position <= self.result.len() && self.result.last() != Some(&0),
            GcdPhase::Done => canonical && self.carry == 0 && self.position == self.result.len() && self.result.last() != Some(&0),
        }
    }

    pub fn resume(record: &SteinCheckpoint, input_sha256: &str, cost_table_sha256: &str) -> Result<Self, ExactWorkError> {
        if record.schema != SCHEMA || record.input_sha256 != input_sha256 || record.cost_table_sha256 != cost_table_sha256
            || record.record_sha256 != record.calculate_hash()? { return Err(ExactWorkError::InvalidCheckpoint); }
        let cursor = &record.cursor;
        Self::reservation(cursor.left_limit as u64, cursor.right_limit as u64)?;
        if !cursor.valid_position() { return Err(ExactWorkError::InvalidCheckpoint); }
        let mut restored = cursor.clone();
        let capacity = Self::result_capacity(cursor.left_limit as u64, cursor.right_limit as u64) as usize;
        restored.result.try_reserve_exact(capacity - restored.result.len()).map_err(|_| ExactWorkError::HostMemory)?;
        Ok(restored)
    }
}

impl SteinCheckpoint {
    fn calculate_hash(&self) -> Result<String, ExactWorkError> {
        let material = serde_json::to_vec(&(&self.schema, &self.input_sha256, &self.cost_table_sha256, &self.cursor))
            .map_err(|_| ExactWorkError::InvalidCheckpoint)?;
        let mut digest = Sha256::new();
        digest.update(SCHEMA.as_bytes());
        digest.update(material);
        Ok(format!("{:x}", digest.finalize()))
    }
}

// Little-endian base-256 arithmetic. Each cursor step is one logical byte
// operation, so even a slice of one credit can make progress. Reserved
// scratch is kept private until the complete magnitude has been produced.
const PRODUCT_SCHEMA: &str = "ddn.exact.magnitude_product.v1";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MagnitudeProduct {
    left: Vec<u8>,
    right: Vec<u8>,
    output: Vec<u8>,
    row: usize,
    column: usize,
    carry: u16,
    scan: usize,
    phase: ProductPhase,
    work: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum ProductPhase { InputScan, Initialize, Accumulate, Carry, Trim, OutputScan, Done }

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MagnitudeProductCheckpoint {
    schema: String,
    input_sha256: String,
    cost_table_sha256: String,
    cursor: MagnitudeProduct,
    record_sha256: String,
}

impl MagnitudeProduct {
    pub fn required_bytes(left: &BigUint, right: &BigUint) -> Result<u64, ExactWorkError> {
        Self::reservation_bytes(magnitude(left), magnitude(right))
    }

    pub fn new(left: &BigUint, right: &BigUint) -> Result<Self, ExactWorkError> {
        let n = magnitude(left);
        let m = magnitude(right);
        Self::reservation(n, m)?;
        let left = if n == 0 { Vec::new() } else { left.to_bytes_le() };
        let right = if m == 0 { Vec::new() } else { right.to_bytes_le() };
        let capacity = if n == 0 || m == 0 { 0 } else { left.len() + right.len() };
        let mut output = Vec::new();
        output.try_reserve_exact(capacity).map_err(|_| ExactWorkError::HostMemory)?;
        Ok(Self { left, right, output, row: 0, column: 0, carry: 0,
            scan: 0, phase: ProductPhase::InputScan, work: 0 })
    }

    fn reservation_bytes(n: u64, m: u64) -> Result<u64, ExactWorkError> {
        // Two input slots, private output scratch and cursor. Reserve the
        // final materialization while scratch is still live, too.
        let width = if n == 0 || m == 0 { 0 } else { sum(&[n,m])? };
        sum(&[16,16,32,16,16,n,m,width,width])
    }

    fn reservation(n: u64, m: u64) -> Result<u64, ExactWorkError> {
        let bytes = Self::reservation_bytes(n, m)?;
        if bytes > NUMERIC_MEMORY_LIMIT { return Err(ExactWorkError::MemoryLimit); }
        Ok(bytes)
    }

    pub fn reserved_bytes(&self) -> u64 {
        Self::reservation(self.left.len() as u64, self.right.len() as u64)
            .expect("a validated product reservation")
    }

    fn width(&self) -> usize {
        if self.left.is_empty() || self.right.is_empty() { 0 }
        else { self.left.len() + self.right.len() }
    }

    pub fn work(&self) -> u64 { self.work }

    /// Number of credits whose execution stays inside the current phase.
    /// The product meter may authorize this entire batch before any write.
    pub fn next_work_batch(&self) -> u64 {
        match self.phase {
            ProductPhase::InputScan => (self.left.len() + self.right.len() - self.scan).max(1) as u64,
            ProductPhase::Initialize => (self.width() - self.output.len()).max(1) as u64,
            ProductPhase::Accumulate => (self.right.len() - self.column) as u64,
            ProductPhase::Carry | ProductPhase::Trim => 1,
            ProductPhase::OutputScan => (self.output.len() - self.scan).max(1) as u64,
            ProductPhase::Done => 0,
        }
    }

    fn step(&mut self) {
        match self.phase {
            ProductPhase::InputScan => {
                if self.scan < self.left.len() + self.right.len() { self.scan += 1; }
                if self.scan == self.left.len() + self.right.len() {
                    self.scan = 0;
                    self.phase = ProductPhase::Initialize;
                }
            }
            ProductPhase::Initialize => {
                if self.output.len() < self.width() { self.output.push(0); }
                if self.output.len() == self.width() {
                    self.phase = if self.width() == 0 { ProductPhase::Trim } else { ProductPhase::Accumulate };
                }
            }
            ProductPhase::Accumulate => {
                let index = self.row + self.column;
                let value = u16::from(self.left[self.row]) * u16::from(self.right[self.column])
                    + u16::from(self.output[index]) + self.carry;
                self.output[index] = value as u8;
                self.carry = value >> 8;
                self.column += 1;
                if self.column == self.right.len() { self.phase = ProductPhase::Carry; }
            }
            ProductPhase::Carry => {
                self.output[self.row + self.right.len()] = self.carry as u8;
                self.carry = 0;
                self.column = 0;
                self.row += 1;
                self.phase = if self.row == self.left.len() { ProductPhase::Trim } else { ProductPhase::Accumulate };
            }
            ProductPhase::Trim => {
                if self.output.last() == Some(&0) { self.output.pop(); }
                else { self.phase = ProductPhase::OutputScan; }
            }
            ProductPhase::OutputScan => {
                if self.scan < self.output.len() { self.scan += 1; }
                if self.scan == self.output.len() { self.phase = ProductPhase::Done; }
            }
            ProductPhase::Done => unreachable!("completed product has no next step"),
        }
    }

    /// Charge the next logical byte step before doing it. A caller may
    /// authorize a cumulative limit smaller than the current slice.
    pub fn advance(&mut self, slice_work: u64, total_limit: u64) -> Result<Progress, ExactWorkError> {
        let mut remaining = slice_work;
        while self.phase != ProductPhase::Done {
            if remaining == 0 { return Ok(Progress::Pending); }
            let next = self.work.checked_add(1).ok_or(ExactWorkError::Overflow)?;
            if next > total_limit { return Err(ExactWorkError::WorkLimit); }
            self.work = next;
            remaining -= 1;
            self.step();
        }
        Ok(Progress::Done(BigUint::from_bytes_le(&self.output)))
    }

    pub fn checkpoint(&self, input_sha256: &str, cost_table_sha256: &str) -> Result<MagnitudeProductCheckpoint, ExactWorkError> {
        let mut record = MagnitudeProductCheckpoint {
            schema: PRODUCT_SCHEMA.into(), input_sha256: input_sha256.into(),
            cost_table_sha256: cost_table_sha256.into(), cursor: self.clone(), record_sha256: String::new(),
        };
        record.record_sha256 = record.calculate_hash()?;
        Ok(record)
    }

    pub fn resume(record: &MagnitudeProductCheckpoint, input_sha256: &str, cost_table_sha256: &str) -> Result<Self, ExactWorkError> {
        if record.schema != PRODUCT_SCHEMA || record.input_sha256 != input_sha256
            || record.cost_table_sha256 != cost_table_sha256 || record.record_sha256 != record.calculate_hash()?
        { return Err(ExactWorkError::InvalidCheckpoint); }
        let cursor = &record.cursor;
        Self::reservation(cursor.left.len() as u64, cursor.right.len() as u64)?;
        let width = cursor.width();
        let valid = cursor.left.last() != Some(&0) && cursor.right.last() != Some(&0)
            && cursor.output.len() <= width && cursor.carry <= 255
            && match cursor.phase {
                ProductPhase::InputScan => cursor.row == 0 && cursor.column == 0 && cursor.carry == 0
                    && cursor.output.is_empty() && cursor.scan <= cursor.left.len() + cursor.right.len(),
                ProductPhase::Initialize => cursor.row == 0 && cursor.column == 0 && cursor.carry == 0
                    && cursor.scan == 0 && cursor.output.iter().all(|byte| *byte == 0),
                ProductPhase::Accumulate => cursor.output.len() == width && cursor.row < cursor.left.len()
                    && cursor.scan == 0 && cursor.column < cursor.right.len(),
                ProductPhase::Carry => cursor.output.len() == width && cursor.row < cursor.left.len()
                    && cursor.scan == 0 && cursor.column == cursor.right.len(),
                ProductPhase::Trim | ProductPhase::OutputScan | ProductPhase::Done => (width == 0 || cursor.row == cursor.left.len())
                    && cursor.column == 0 && cursor.carry == 0
                    && match cursor.phase {
                        ProductPhase::Trim => cursor.scan == 0,
                        ProductPhase::OutputScan => cursor.scan <= cursor.output.len() && cursor.output.last() != Some(&0),
                        ProductPhase::Done => cursor.scan == cursor.output.len() && cursor.output.last() != Some(&0),
                        _ => unreachable!(),
                    },
            };
        if !valid { return Err(ExactWorkError::InvalidCheckpoint); }
        let mut restored = cursor.clone();
        restored.output.try_reserve_exact(width - restored.output.len()).map_err(|_| ExactWorkError::HostMemory)?;
        Ok(restored)
    }
}

impl MagnitudeProductCheckpoint {
    fn calculate_hash(&self) -> Result<String, ExactWorkError> {
        let material = serde_json::to_vec(&(&self.schema, &self.input_sha256, &self.cost_table_sha256, &self.cursor))
            .map_err(|_| ExactWorkError::InvalidCheckpoint)?;
        let mut digest = Sha256::new();
        digest.update(PRODUCT_SCHEMA.as_bytes());
        digest.update(material);
        Ok(format!("{:x}", digest.finalize()))
    }
}

const DIVISION_SCHEMA: &str = "ddn.exact.magnitude_division.v1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DivisionProgress {
    Pending,
    Done { quotient: BigUint, remainder: BigUint },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum DivisionPhase {
    InputScan, InitializeQuotient, InitializeRemainder, BeginBit,
    Shift, Compare, Subtract, SetQuotient, TrimQuotient, TrimRemainder,
    ScanQuotient, ScanRemainder, Done,
}

/// Binary long division over fixed-width base-256 scratch. Neither partial
/// quotient nor remainder is an externally observable numerical result.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MagnitudeDivision {
    dividend: Vec<u8>,
    divisor: Vec<u8>,
    quotient: Vec<u8>,
    remainder: Vec<u8>,
    bit: usize,
    position: usize,
    carry: u8,
    comparison: i8,
    partial_credit: u8,
    phase: DivisionPhase,
    work: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MagnitudeDivisionCheckpoint {
    schema: String,
    input_sha256: String,
    cost_table_sha256: String,
    cursor: MagnitudeDivision,
    record_sha256: String,
}

impl MagnitudeDivision {
    pub fn new(dividend: &BigUint, divisor: &BigUint) -> Result<Self, ExactWorkError> {
        let n = magnitude(dividend);
        let m = magnitude(divisor);
        Self::reservation(n, m)?;
        let mut quotient = Vec::new();
        let mut remainder = Vec::new();
        quotient.try_reserve_exact(n as usize).map_err(|_| ExactWorkError::HostMemory)?;
        remainder.try_reserve_exact(m as usize + 1).map_err(|_| ExactWorkError::HostMemory)?;
        Ok(Self {
            dividend: if n == 0 { Vec::new() } else { dividend.to_bytes_le() },
            divisor: divisor.to_bytes_le(), quotient, remainder,
            bit: dividend.bits() as usize, position: 0, carry: 0, comparison: 0,
            partial_credit: 0, phase: DivisionPhase::InputScan, work: 0,
        })
    }

    fn reservation(n: u64, m: u64) -> Result<u64, ExactWorkError> {
        if m == 0 { return Err(ExactWorkError::DivisionByZero); }
        // Two input slots, two scratch buffers, two eventual output slots,
        // and a cursor. The remainder scratch has one extra byte for shifts.
        let bytes = sum(&[32,32,32,32,n,m,n,m,1,n,m])?;
        if bytes > NUMERIC_MEMORY_LIMIT { return Err(ExactWorkError::MemoryLimit); }
        Ok(bytes)
    }

    pub fn reserved_bytes(&self) -> u64 {
        Self::reservation(self.dividend.len() as u64, self.divisor.len() as u64)
            .expect("a validated division reservation")
    }

    fn remainder_width(&self) -> usize { self.divisor.len() + 1 }

    fn bit_length(&self) -> usize {
        self.dividend.last().map_or(0, |last| (self.dividend.len() - 1) * 8 + 8 - last.leading_zeros() as usize)
    }

    fn divisor_byte(&self, index: usize) -> u8 {
        self.divisor.get(index).copied().unwrap_or(0)
    }

    pub fn work(&self) -> u64 { self.work }

    pub fn next_work_batch(&self) -> u64 {
        let steps = match self.phase {
            DivisionPhase::InputScan => self.dividend.len() + self.divisor.len() - self.position,
            DivisionPhase::InitializeQuotient => (self.dividend.len() - self.quotient.len()).max(1),
            DivisionPhase::InitializeRemainder => self.remainder_width() - self.remainder.len(),
            DivisionPhase::Shift | DivisionPhase::Subtract => self.remainder_width() - self.position,
            DivisionPhase::Compare => self.position,
            DivisionPhase::ScanQuotient => (self.quotient.len() - self.position).max(1),
            DivisionPhase::ScanRemainder => (self.remainder.len() - self.position).max(1),
            DivisionPhase::Done => return 0,
            _ => 1,
        };
        steps as u64 * u64::from(self.step_cost()) - u64::from(self.partial_credit)
    }

    fn step_cost(&self) -> u8 {
        match self.phase {
            DivisionPhase::Shift | DivisionPhase::Compare => 2,
            DivisionPhase::Subtract => 3,
            _ => 1,
        }
    }

    fn step(&mut self) {
        match self.phase {
            DivisionPhase::InputScan => {
                self.position += 1;
                if self.position == self.dividend.len() + self.divisor.len() {
                    self.position = 0;
                    self.phase = DivisionPhase::InitializeQuotient;
                }
            }
            DivisionPhase::InitializeQuotient => {
                if self.quotient.len() < self.dividend.len() { self.quotient.push(0); }
                if self.quotient.len() == self.dividend.len() { self.phase = DivisionPhase::InitializeRemainder; }
            }
            DivisionPhase::InitializeRemainder => {
                self.remainder.push(0);
                if self.remainder.len() == self.remainder_width() { self.phase = DivisionPhase::BeginBit; }
            }
            DivisionPhase::BeginBit => {
                if self.bit == 0 { self.phase = DivisionPhase::TrimQuotient; }
                else {
                    self.bit -= 1;
                    self.carry = (self.dividend[self.bit / 8] >> (self.bit % 8)) & 1;
                    self.position = 0;
                    self.comparison = 0;
                    self.phase = DivisionPhase::Shift;
                }
            }
            DivisionPhase::Shift => {
                let byte = &mut self.remainder[self.position];
                let next = *byte >> 7;
                *byte = (*byte << 1) | self.carry;
                self.carry = next;
                self.position += 1;
                if self.position == self.remainder_width() {
                    debug_assert_eq!(self.carry, 0);
                    self.phase = DivisionPhase::Compare;
                }
            }
            DivisionPhase::Compare => {
                self.position -= 1;
                let left = self.remainder[self.position];
                let right = self.divisor_byte(self.position);
                if self.comparison == 0 {
                    self.comparison = match left.cmp(&right) { Ordering::Less => -1, Ordering::Equal => 0, Ordering::Greater => 1 };
                }
                if self.position == 0 {
                    self.phase = if self.comparison < 0 { DivisionPhase::SetQuotient } else { DivisionPhase::Subtract };
                }
            }
            DivisionPhase::Subtract => {
                let value = i16::from(self.remainder[self.position]) - i16::from(self.divisor_byte(self.position)) - i16::from(self.carry);
                self.remainder[self.position] = value as u8;
                self.carry = u8::from(value < 0);
                self.position += 1;
                if self.position == self.remainder_width() {
                    debug_assert_eq!(self.carry, 0);
                    self.position = 0;
                    self.phase = DivisionPhase::SetQuotient;
                }
            }
            DivisionPhase::SetQuotient => {
                if self.comparison >= 0 { self.quotient[self.bit / 8] |= 1 << (self.bit % 8); }
                self.comparison = 0;
                self.phase = DivisionPhase::BeginBit;
            }
            DivisionPhase::TrimQuotient => {
                if self.quotient.last() == Some(&0) { self.quotient.pop(); }
                else { self.phase = DivisionPhase::TrimRemainder; }
            }
            DivisionPhase::TrimRemainder => {
                if self.remainder.last() == Some(&0) { self.remainder.pop(); }
                else { self.phase = DivisionPhase::ScanQuotient; }
            }
            DivisionPhase::ScanQuotient => {
                if self.position < self.quotient.len() { self.position += 1; }
                if self.position == self.quotient.len() { self.position = 0; self.phase = DivisionPhase::ScanRemainder; }
            }
            DivisionPhase::ScanRemainder => {
                if self.position < self.remainder.len() { self.position += 1; }
                if self.position == self.remainder.len() { self.phase = DivisionPhase::Done; }
            }
            DivisionPhase::Done => unreachable!("completed division has no next step"),
        }
    }

    pub fn advance(&mut self, slice_work: u64, total_limit: u64) -> Result<DivisionProgress, ExactWorkError> {
        let mut remaining = slice_work;
        while self.phase != DivisionPhase::Done {
            if remaining == 0 { return Ok(DivisionProgress::Pending); }
            let next = self.work.checked_add(1).ok_or(ExactWorkError::Overflow)?;
            if next > total_limit { return Err(ExactWorkError::WorkLimit); }
            self.work = next;
            remaining -= 1;
            self.partial_credit += 1;
            if self.partial_credit == self.step_cost() {
                self.partial_credit = 0;
                self.step();
            }
        }
        Ok(DivisionProgress::Done { quotient: BigUint::from_bytes_le(&self.quotient), remainder: BigUint::from_bytes_le(&self.remainder) })
    }

    pub fn checkpoint(&self, input_sha256: &str, cost_table_sha256: &str) -> Result<MagnitudeDivisionCheckpoint, ExactWorkError> {
        let mut record = MagnitudeDivisionCheckpoint {
            schema: DIVISION_SCHEMA.into(), input_sha256: input_sha256.into(),
            cost_table_sha256: cost_table_sha256.into(), cursor: self.clone(), record_sha256: String::new(),
        };
        record.record_sha256 = record.calculate_hash()?;
        Ok(record)
    }

    fn valid_position(&self) -> bool {
        let end = self.bit_length();
        let width = self.remainder_width();
        let initialized = self.quotient.len() == self.dividend.len() && self.remainder.len() == width;
        if self.dividend.last() == Some(&0) || self.divisor.last() == Some(&0)
            || self.quotient.len() > self.dividend.len() || self.remainder.len() > width
            || self.bit > end || self.carry > 1 || !(-1..=1).contains(&self.comparison)
            || self.partial_credit >= self.step_cost() { return false; }
        match self.phase {
            DivisionPhase::InputScan => self.bit == end && self.position < self.dividend.len() + self.divisor.len()
                && self.quotient.is_empty() && self.remainder.is_empty(),
            DivisionPhase::InitializeQuotient => self.bit == end && self.position == 0 && self.remainder.is_empty()
                && self.quotient.iter().all(|byte| *byte == 0),
            DivisionPhase::InitializeRemainder => self.bit == end && self.position == 0 && self.quotient.len() == self.dividend.len()
                && self.remainder.len() < width && self.remainder.iter().all(|byte| *byte == 0),
            DivisionPhase::BeginBit => initialized && self.position == 0 && self.carry == 0 && self.comparison == 0,
            DivisionPhase::Shift => initialized && self.bit < end && self.position < width && self.comparison == 0,
            DivisionPhase::Compare => initialized && self.bit < end && (1..=width).contains(&self.position) && self.carry == 0,
            DivisionPhase::Subtract => initialized && self.bit < end && self.position < width && self.comparison >= 0,
            DivisionPhase::SetQuotient => initialized && self.bit < end && self.position == 0 && self.carry == 0,
            DivisionPhase::TrimQuotient => self.bit == 0 && self.position == 0 && self.remainder.len() == width,
            DivisionPhase::TrimRemainder => self.bit == 0 && self.position == 0 && self.quotient.last() != Some(&0),
            DivisionPhase::ScanQuotient => self.bit == 0 && self.position <= self.quotient.len() && self.remainder.last() != Some(&0),
            DivisionPhase::ScanRemainder => self.bit == 0 && self.position <= self.remainder.len() && self.remainder.last() != Some(&0),
            DivisionPhase::Done => self.bit == 0 && self.position == self.remainder.len()
                && self.remainder.last() != Some(&0) && self.quotient.last() != Some(&0),
        }
    }

    pub fn resume(record: &MagnitudeDivisionCheckpoint, input_sha256: &str, cost_table_sha256: &str) -> Result<Self, ExactWorkError> {
        if record.schema != DIVISION_SCHEMA || record.input_sha256 != input_sha256
            || record.cost_table_sha256 != cost_table_sha256 || record.record_sha256 != record.calculate_hash()?
        { return Err(ExactWorkError::InvalidCheckpoint); }
        let cursor = &record.cursor;
        Self::reservation(cursor.dividend.len() as u64, cursor.divisor.len() as u64)?;
        if !cursor.valid_position() { return Err(ExactWorkError::InvalidCheckpoint); }
        let mut restored = cursor.clone();
        restored.quotient.try_reserve_exact(restored.dividend.len() - restored.quotient.len()).map_err(|_| ExactWorkError::HostMemory)?;
        restored.remainder.try_reserve_exact(restored.remainder_width() - restored.remainder.len()).map_err(|_| ExactWorkError::HostMemory)?;
        Ok(restored)
    }
}

impl MagnitudeDivisionCheckpoint {
    fn calculate_hash(&self) -> Result<String, ExactWorkError> {
        let material = serde_json::to_vec(&(&self.schema, &self.input_sha256, &self.cost_table_sha256, &self.cursor))
            .map_err(|_| ExactWorkError::InvalidCheckpoint)?;
        let mut digest = Sha256::new();
        digest.update(DIVISION_SCHEMA.as_bytes());
        digest.update(material);
        Ok(format!("{:x}", digest.finalize()))
    }
}

const RATIONAL_PRODUCT_SCHEMA: &str = "ddn.exact.rational_product.v1";

/// Only the completed, exactly divided GCD path creates this value.
/// The execution carrier can adopt it without repeating unmetered GCD.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReducedRatio(BigRational);

impl ReducedRatio {
    pub fn into_ratio(self) -> BigRational { self.0 }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RationalProgress { Pending, Done(ReducedRatio) }

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum RationalProductStage {
    Numerator { numerator: MagnitudeProduct, denominator: MagnitudeProduct },
    Denominator { numerator: Vec<u8>, denominator: MagnitudeProduct },
    Gcd { numerator: Vec<u8>, denominator: Vec<u8>, cursor: SteinGcd },
    ReduceNumerator { denominator: Vec<u8>, gcd: Vec<u8>, cursor: MagnitudeDivision },
    ReduceDenominator { numerator: Vec<u8>, cursor: MagnitudeDivision },
    Done { numerator: Vec<u8>, denominator: Vec<u8> },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RationalProduct {
    negative: bool,
    numerator_bound: u64,
    denominator_bound: u64,
    reserved_bytes: u64,
    work: u64,
    stage: RationalProductStage,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RationalProductCheckpoint {
    schema: String,
    input_sha256: String,
    cost_table_sha256: String,
    cursor: RationalProduct,
    record_sha256: String,
}

fn canonical_bytes(value: &BigUint) -> Vec<u8> {
    if value.bits() == 0 { Vec::new() } else { value.to_bytes_le() }
}

impl RationalProduct {
    fn operands<'a>(left: &'a BigRational, right: &'a BigRational, division: bool)
        -> Result<([&'a BigUint; 2], [&'a BigUint; 2]), ExactWorkError>
    {
        if division && right.numer().bits() == 0 { return Err(ExactWorkError::DivisionByZero); }
        let numerator = [left.numer().magnitude(), if division { right.denom().magnitude() } else { right.numer().magnitude() }];
        let denominator = [left.denom().magnitude(), if division { right.numer().magnitude() } else { right.denom().magnitude() }];
        Ok((numerator, denominator))
    }

    fn product_bound(left: u64, right: u64) -> Result<u64, ExactWorkError> {
        if left == 0 || right == 0 { Ok(0) } else { sum(&[left, right]) }
    }

    fn required_for(n: u64, d: u64, product_reservation: u64) -> Result<u64, ExactWorkError> {
        let g = SteinGcd::result_capacity(n, d);
        // Bounds cover simultaneously live child buffers, retained operands,
        // the next stage's construction, and the outer cursor. A later stage
        // releases its predecessor rather than retaining all stage scratch.
        let gcd = sum(&[96, n, d, g, g, n, d, 32])?;
        let reduce_n = sum(&[129, n, n, n, g, g, g, d, g, 32])?;
        let reduce_d = sum(&[129, d, d, d, g, g, g, n, 16])?;
        sum(&[32, product_reservation.max(gcd).max(reduce_n).max(reduce_d)])
    }

    pub fn required_bytes(left: &BigRational, right: &BigRational, division: bool) -> Result<u64, ExactWorkError> {
        let (n, d) = Self::operands(left, right, division)?;
        let (a,b,c,e) = (magnitude(n[0]), magnitude(n[1]), magnitude(d[0]), magnitude(d[1]));
        let nbound = Self::product_bound(a,b)?;
        let dbound = Self::product_bound(c,e)?;
        let products = sum(&[MagnitudeProduct::reservation_bytes(a,b)?, MagnitudeProduct::reservation_bytes(c,e)?])?;
        Self::required_for(nbound, dbound, products)
    }

    pub fn new(left: &BigRational, right: &BigRational, division: bool) -> Result<Self, ExactWorkError> {
        let required = Self::required_bytes(left, right, division)?;
        if required > NUMERIC_MEMORY_LIMIT { return Err(ExactWorkError::MemoryLimit); }
        let (n, d) = Self::operands(left, right, division)?;
        let numerator_bound = Self::product_bound(magnitude(n[0]), magnitude(n[1]))?;
        let denominator_bound = Self::product_bound(magnitude(d[0]), magnitude(d[1]))?;
        let numerator = MagnitudeProduct::new(n[0], n[1])?;
        let denominator = MagnitudeProduct::new(d[0], d[1])?;
        let negative = (left.numer().sign() == Sign::Minus) != (right.numer().sign() == Sign::Minus);
        Ok(Self { negative, numerator_bound, denominator_bound, reserved_bytes: required, work: 0,
            stage: RationalProductStage::Numerator { numerator, denominator } })
    }

    pub fn work(&self) -> u64 { self.work }

    pub fn reserved_bytes(&self) -> u64 { self.reserved_bytes }

    pub fn next_work_batch(&self) -> u64 {
        match &self.stage {
            RationalProductStage::Numerator { numerator, .. } => numerator.next_work_batch(),
            RationalProductStage::Denominator { denominator, .. } => denominator.next_work_batch(),
            RationalProductStage::Gcd { cursor, .. } => cursor.next_work_batch(),
            RationalProductStage::ReduceNumerator { cursor, .. } | RationalProductStage::ReduceDenominator { cursor, .. } => cursor.next_work_batch(),
            RationalProductStage::Done { .. } => 0,
        }
    }

    fn advance_batch(&mut self, amount: u64) -> Result<(), ExactWorkError> {
        use RationalProductStage as Stage;
        enum Completed { Magnitude(BigUint), Division(BigUint, BigUint) }
        let completed = match &mut self.stage {
            Stage::Numerator { numerator, .. } => match numerator.advance(amount, u64::MAX)? {
                Progress::Pending => return Ok(()), Progress::Done(value) => Completed::Magnitude(value),
            },
            Stage::Denominator { denominator, .. } => match denominator.advance(amount, u64::MAX)? {
                Progress::Pending => return Ok(()), Progress::Done(value) => Completed::Magnitude(value),
            },
            Stage::Gcd { cursor, .. } => match cursor.advance(amount, u64::MAX)? {
                Progress::Pending => return Ok(()), Progress::Done(value) => Completed::Magnitude(value),
            },
            Stage::ReduceNumerator { cursor, .. } | Stage::ReduceDenominator { cursor, .. } => match cursor.advance(amount, u64::MAX)? {
                DivisionProgress::Pending => return Ok(()), DivisionProgress::Done { quotient, remainder } => Completed::Division(quotient, remainder),
            },
            Stage::Done { .. } => return Ok(()),
        };
        let old = std::mem::replace(&mut self.stage, Stage::Done { numerator: Vec::new(), denominator: Vec::new() });
        self.stage = match (old, completed) {
            (Stage::Numerator { denominator, .. }, Completed::Magnitude(value)) =>
                Stage::Denominator { numerator: canonical_bytes(&value), denominator },
            (Stage::Denominator { numerator, .. }, Completed::Magnitude(value)) => {
                let denominator = canonical_bytes(&value);
                let cursor = SteinGcd::new(BigUint::from_bytes_le(&numerator), value)?;
                Stage::Gcd { numerator, denominator, cursor }
            }
            (Stage::Gcd { numerator, denominator, .. }, Completed::Magnitude(gcd)) => {
                let cursor = MagnitudeDivision::new(&BigUint::from_bytes_le(&numerator), &gcd)?;
                Stage::ReduceNumerator { denominator, gcd: canonical_bytes(&gcd), cursor }
            }
            (Stage::ReduceNumerator { denominator, gcd, .. }, Completed::Division(quotient, remainder)) => {
                if remainder.bits() != 0 { return Err(ExactWorkError::InvalidCheckpoint); }
                let cursor = MagnitudeDivision::new(&BigUint::from_bytes_le(&denominator), &BigUint::from_bytes_le(&gcd))?;
                Stage::ReduceDenominator { numerator: canonical_bytes(&quotient), cursor }
            }
            (Stage::ReduceDenominator { numerator, .. }, Completed::Division(quotient, remainder)) => {
                if remainder.bits() != 0 || quotient.bits() == 0 { return Err(ExactWorkError::InvalidCheckpoint); }
                Stage::Done { numerator, denominator: canonical_bytes(&quotient) }
            }
            _ => return Err(ExactWorkError::InvalidCheckpoint),
        };
        Ok(())
    }

    pub fn advance(&mut self, mut slice_work: u64, total_limit: u64) -> Result<RationalProgress, ExactWorkError> {
        loop {
            if let RationalProductStage::Done { numerator, denominator } = &self.stage {
                let sign = if self.negative { Sign::Minus } else { Sign::Plus };
                let numerator = BigInt::from_biguint(sign, BigUint::from_bytes_le(numerator));
                let denominator = BigInt::from_biguint(Sign::Plus, BigUint::from_bytes_le(denominator));
                return Ok(RationalProgress::Done(ReducedRatio(BigRational::new_raw(numerator, denominator))));
            }
            if slice_work == 0 { return Ok(RationalProgress::Pending); }
            if self.work >= total_limit { return Err(ExactWorkError::WorkLimit); }
            let available = self.next_work_batch();
            if available == 0 { return Err(ExactWorkError::InvalidCheckpoint); }
            let amount = available.min(slice_work).min(total_limit - self.work);
            self.work = sum(&[self.work, amount])?;
            slice_work -= amount;
            self.advance_batch(amount)?;
        }
    }

    pub fn checkpoint(&self, input_sha256: &str, cost_table_sha256: &str) -> Result<RationalProductCheckpoint, ExactWorkError> {
        let mut record = RationalProductCheckpoint { schema: RATIONAL_PRODUCT_SCHEMA.into(), input_sha256: input_sha256.into(),
            cost_table_sha256: cost_table_sha256.into(), cursor: self.clone(), record_sha256: String::new() };
        record.record_sha256 = record.calculate_hash()?;
        Ok(record)
    }

    pub fn resume(record: &RationalProductCheckpoint, input_sha256: &str, cost_table_sha256: &str) -> Result<Self, ExactWorkError> {
        if record.schema != RATIONAL_PRODUCT_SCHEMA || record.input_sha256 != input_sha256 || record.cost_table_sha256 != cost_table_sha256
            || record.record_sha256 != record.calculate_hash()? { return Err(ExactWorkError::InvalidCheckpoint); }
        let mut restored = record.cursor.clone();
        if restored.reserved_bytes > NUMERIC_MEMORY_LIMIT || restored.denominator_bound == 0
            || Self::required_for(restored.numerator_bound, restored.denominator_bound, 0)? > restored.reserved_bytes {
            return Err(ExactWorkError::InvalidCheckpoint);
        }
        // The parent record binds the actual stage and its operands. Each
        // child admits its own retained byte positions before it can advance.
        let canonical = |bytes: &[u8], bound: u64| bytes.last() != Some(&0) && bytes.len() as u64 <= bound;
        match &mut restored.stage {
            RationalProductStage::Numerator { numerator, denominator } => {
                *numerator = MagnitudeProduct::resume(&numerator.checkpoint(input_sha256,cost_table_sha256)?,input_sha256,cost_table_sha256)?;
                *denominator = MagnitudeProduct::resume(&denominator.checkpoint(input_sha256,cost_table_sha256)?,input_sha256,cost_table_sha256)?;
            }
            RationalProductStage::Denominator { numerator, denominator } if canonical(numerator, restored.numerator_bound) => {
                *denominator = MagnitudeProduct::resume(&denominator.checkpoint(input_sha256,cost_table_sha256)?,input_sha256,cost_table_sha256)?;
            }
            RationalProductStage::Gcd { numerator, denominator, cursor }
                if canonical(numerator, restored.numerator_bound) && canonical(denominator, restored.denominator_bound) && !denominator.is_empty() => {
                *cursor = SteinGcd::resume(&cursor.checkpoint(input_sha256,cost_table_sha256)?,input_sha256,cost_table_sha256)?;
            }
            RationalProductStage::ReduceNumerator { denominator, gcd, cursor }
                if canonical(denominator, restored.denominator_bound) && !denominator.is_empty() && canonical(gcd, restored.denominator_bound) && !gcd.is_empty() => {
                *cursor = MagnitudeDivision::resume(&cursor.checkpoint(input_sha256,cost_table_sha256)?,input_sha256,cost_table_sha256)?;
            }
            RationalProductStage::ReduceDenominator { numerator, cursor } if canonical(numerator, restored.numerator_bound) => {
                *cursor = MagnitudeDivision::resume(&cursor.checkpoint(input_sha256,cost_table_sha256)?,input_sha256,cost_table_sha256)?;
            }
            RationalProductStage::Done { numerator, denominator }
                if canonical(numerator, restored.numerator_bound) && canonical(denominator, restored.denominator_bound) && !denominator.is_empty() => {},
            _ => return Err(ExactWorkError::InvalidCheckpoint),
        }
        let stage_bytes = match &restored.stage {
            RationalProductStage::Numerator { numerator, denominator } => sum(&[numerator.reserved_bytes(), denominator.reserved_bytes()])?,
            RationalProductStage::Denominator { numerator, denominator } => sum(&[16,numerator.len() as u64,denominator.reserved_bytes()])?,
            RationalProductStage::Gcd { numerator, denominator, cursor } => sum(&[32,numerator.len() as u64,denominator.len() as u64,cursor.reserved_bytes()])?,
            RationalProductStage::ReduceNumerator { denominator, gcd, cursor } => sum(&[32,denominator.len() as u64,gcd.len() as u64,cursor.reserved_bytes()])?,
            RationalProductStage::ReduceDenominator { numerator, cursor } => sum(&[16,numerator.len() as u64,cursor.reserved_bytes()])?,
            RationalProductStage::Done { numerator, denominator } => sum(&[32,numerator.len() as u64,denominator.len() as u64])?,
        };
        if sum(&[32,stage_bytes])? > restored.reserved_bytes { return Err(ExactWorkError::InvalidCheckpoint); }
        Ok(restored)
    }
}

impl RationalProductCheckpoint {
    fn calculate_hash(&self) -> Result<String, ExactWorkError> {
        let material = serde_json::to_vec(&(&self.schema, &self.input_sha256, &self.cost_table_sha256, &self.cursor))
            .map_err(|_| ExactWorkError::InvalidCheckpoint)?;
        let mut digest = Sha256::new();
        digest.update(RATIONAL_PRODUCT_SCHEMA.as_bytes());
        digest.update(material);
        Ok(format!("{:x}", digest.finalize()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use num_integer::Integer;
    use num_traits::Zero;
    #[test]
    fn rational_product_normalizes_and_resumes_every_stage() {
        fn ratio(n: i64, d: i64) -> BigRational { BigRational::new(n.into(), d.into()) }
        for (left, right, division) in [
            (ratio(1,3),ratio(3,2),false), (ratio(-7,4),ratio(8,21),false),
            (ratio(99,100),ratio(99,100),false), (ratio(0,1),ratio(7,9),false),
            (ratio(0,1),ratio(7,9),true), (ratio(-3,7),ratio(-6,21),true),
            (ratio(7,1),ratio(-2,1),true),
        ] {
            let expected = if division { &left / &right } else { &left * &right };
            let mut whole = RationalProduct::new(&left,&right,division).unwrap();
            assert_eq!(whole.advance(u64::MAX,u64::MAX).unwrap(),RationalProgress::Done(ReducedRatio(expected.clone())));
            let mut chunked = RationalProduct::new(&left,&right,division).unwrap();
            loop {
                let progress = chunked.advance(1,whole.work()).unwrap();
                let saved=chunked.checkpoint("source","table").unwrap();
                assert_eq!(RationalProduct::resume(&saved,"source","other"),Err(ExactWorkError::InvalidCheckpoint));
                let bytes=serde_json::to_vec(&saved).unwrap();
                chunked=RationalProduct::resume(&serde_json::from_slice(&bytes).unwrap(),"source","table").unwrap();
                if progress != RationalProgress::Pending { assert_eq!(progress,RationalProgress::Done(ReducedRatio(expected.clone()))); break; }
            }
            assert_eq!(whole.work(),chunked.work());
            let mut limited=RationalProduct::new(&left,&right,division).unwrap();
            assert_eq!(limited.advance(u64::MAX,whole.work()-1),Err(ExactWorkError::WorkLimit));
            assert_eq!(limited.advance(1,whole.work()).unwrap(),RationalProgress::Done(ReducedRatio(expected)));
        }
        assert_eq!(RationalProduct::new(&ratio(1,2),&ratio(0,1),true),Err(ExactWorkError::DivisionByZero));
    }

    #[test]
    fn gcd_one_credit_checkpoint_and_reservation_boundaries() {
        let pairs = [
            (BigUint::zero(), BigUint::zero()),
            (BigUint::zero(), 255u32.into()),
            (255u32.into(), BigUint::zero()),
            (255u32.into(), 255u32.into()),
            (69u32.into(), 15u32.into()),
            (BigUint::from(45u32) << 29usize, BigUint::from(75u32) << 29usize),
            (BigUint::from(99991u32), BigUint::from(49999u32)),
        ];
        for (left, right) in pairs {
            let expected = Progress::Done(left.gcd(&right));
            let mut whole = SteinGcd::new(left.clone(), right.clone()).unwrap();
            assert_eq!(whole.advance(u64::MAX, u64::MAX).unwrap(), expected);
            let mut chunked = SteinGcd::new(left.clone(), right.clone()).unwrap();
            loop {
                let progress = chunked.advance(1, whole.work()).unwrap();
                let saved = chunked.checkpoint("source", "table").unwrap();
                assert_eq!(SteinGcd::resume(&saved, "changed-source", "table"), Err(ExactWorkError::InvalidCheckpoint));
                let mut altered = saved.clone();
                altered.cursor.work += 1;
                assert_eq!(SteinGcd::resume(&altered, "source", "table"), Err(ExactWorkError::InvalidCheckpoint));
                let bytes = serde_json::to_vec(&saved).unwrap();
                chunked = SteinGcd::resume(&serde_json::from_slice(&bytes).unwrap(), "source", "table").unwrap();
                if progress != Progress::Pending { assert_eq!(progress, expected); break; }
            }
            assert_eq!(whole.work(), chunked.work());
            let mut limited = SteinGcd::new(left, right).unwrap();
            assert_eq!(limited.advance(u64::MAX, whole.work() - 1), Err(ExactWorkError::WorkLimit));
            assert_eq!(limited.advance(1, whole.work()).unwrap(), expected);
        }
        assert_eq!(SteinGcd::reservation(NUMERIC_MEMORY_LIMIT - 99, 1), Ok(NUMERIC_MEMORY_LIMIT));
        assert_eq!(SteinGcd::reservation(NUMERIC_MEMORY_LIMIT - 98, 1), Err(ExactWorkError::MemoryLimit));
        assert_eq!(SteinGcd::reservation(u64::MAX, 1), Err(ExactWorkError::Overflow));
        for left in 0u32..64 {
            for right in 0u32..64 {
                let mut gcd = SteinGcd::new(left.into(), right.into()).unwrap();
                assert_eq!(gcd.advance(u64::MAX, u64::MAX).unwrap(), Progress::Done(left.gcd(&right).into()));
            }
        }
    }

    #[test]
    fn deterministic_division_work_and_checkpoint_boundaries() {
        let pairs = [
            (0u32.into(), 7u32.into()),
            (3u32.into(), 7u32.into()),
            (7u32.into(), 7u32.into()),
            (255u32.into(), 1u32.into()),
            (65535u32.into(), 257u32.into()),
            (65535u32.into(), 256u32.into()),
            ((BigUint::from(1u32) << 113usize) - 1u32, (BigUint::from(1u32) << 31usize) + 257u32),
        ];
        for (dividend, divisor) in pairs {
            let (quotient, remainder) = dividend.div_rem(&divisor);
            let expected = DivisionProgress::Done { quotient, remainder };
            let mut whole = MagnitudeDivision::new(&dividend, &divisor).unwrap();
            assert_eq!(whole.advance(u64::MAX, u64::MAX).unwrap(), expected);
            let mut chunked = MagnitudeDivision::new(&dividend, &divisor).unwrap();
            loop {
                let progress = chunked.advance(1, whole.work()).unwrap();
                let checkpoint = chunked.checkpoint("source", "cost-table").unwrap();
                assert_eq!(MagnitudeDivision::resume(&checkpoint, "source", "other-table"), Err(ExactWorkError::InvalidCheckpoint));
                assert_eq!(MagnitudeDivision::resume(&checkpoint, "other-source", "cost-table"), Err(ExactWorkError::InvalidCheckpoint));
                let mut altered = checkpoint.clone();
                altered.cursor.work += 1;
                assert_eq!(MagnitudeDivision::resume(&altered, "source", "cost-table"), Err(ExactWorkError::InvalidCheckpoint));
                let bytes = serde_json::to_vec(&checkpoint).unwrap();
                chunked = MagnitudeDivision::resume(&serde_json::from_slice(&bytes).unwrap(), "source", "cost-table").unwrap();
                if progress != DivisionProgress::Pending { assert_eq!(progress, expected); break; }
            }
            assert_eq!(whole.work(), chunked.work());
            assert_eq!(whole.reserved_bytes(), chunked.reserved_bytes());
            let mut limited = MagnitudeDivision::new(&dividend, &divisor).unwrap();
            assert_eq!(limited.advance(0, whole.work()).unwrap(), DivisionProgress::Pending);
            assert_eq!(limited.advance(u64::MAX, whole.work() - 1), Err(ExactWorkError::WorkLimit));
            assert_eq!(limited.advance(1, whole.work()).unwrap(), expected);
        }
    }

    #[test]
    fn division_logical_reservation_and_zero_divisor() {
        assert_eq!(MagnitudeDivision::new(&BigUint::zero(), &BigUint::zero()), Err(ExactWorkError::DivisionByZero));
        assert_eq!(MagnitudeDivision::new(&7u32.into(), &BigUint::zero()), Err(ExactWorkError::DivisionByZero));
        let n = (NUMERIC_MEMORY_LIMIT - 129) / 3 - 1;
        assert!(MagnitudeDivision::reservation(n, 1).unwrap() <= NUMERIC_MEMORY_LIMIT);
        assert_eq!(MagnitudeDivision::reservation(n + 1, 1), Err(ExactWorkError::MemoryLimit));
        assert_eq!(MagnitudeDivision::reservation(u64::MAX, 1), Err(ExactWorkError::Overflow));
        for dividend in 0u32..=127 {
            for divisor in 1u32..=31 {
                let mut cursor = MagnitudeDivision::new(&dividend.into(), &divisor.into()).unwrap();
                assert_eq!(cursor.advance(u64::MAX, u64::MAX).unwrap(), DivisionProgress::Done {
                    quotient: (dividend / divisor).into(), remainder: (dividend % divisor).into(),
                });
            }
        }
    }

    #[test]
    fn deterministic_product_work_and_checkpoint_boundaries() {
        let pairs = [
            (BigUint::zero(), BigUint::zero()),
            (BigUint::zero(), 31u32.into()),
            (31u32.into(), BigUint::zero()),
            (255u32.into(), 255u32.into()),
            (256u32.into(), 256u32.into()),
            (65535u32.into(), 65535u32.into()),
            ((BigUint::from(1u32) << 113usize) - 1u32, (BigUint::from(1u32) << 191usize) - 1u32),
        ];
        for (left, right) in pairs {
            let expected = Progress::Done(&left * &right);
            let mut whole = MagnitudeProduct::new(&left, &right).unwrap();
            assert_eq!(whole.advance(u64::MAX, u64::MAX).unwrap(), expected);
            let mut chunked = MagnitudeProduct::new(&left, &right).unwrap();
            loop {
                let progress = chunked.advance(1, whole.work()).unwrap();
                let saved = chunked.checkpoint("source", "cost-table").unwrap();
                assert_eq!(MagnitudeProduct::resume(&saved, "changed-source", "cost-table"), Err(ExactWorkError::InvalidCheckpoint));
                assert_eq!(MagnitudeProduct::resume(&saved, "source", "changed-table"), Err(ExactWorkError::InvalidCheckpoint));
                let mut altered = saved.clone();
                altered.cursor.work += 1;
                assert_eq!(MagnitudeProduct::resume(&altered, "source", "cost-table"), Err(ExactWorkError::InvalidCheckpoint));
                let bytes = serde_json::to_vec(&saved).unwrap();
                let record = serde_json::from_slice(&bytes).unwrap();
                chunked = MagnitudeProduct::resume(&record, "source", "cost-table").unwrap();
                if progress != Progress::Pending { assert_eq!(progress, expected); break; }
            }
            assert_eq!(whole.work(), chunked.work());
            assert_eq!(whole.reserved_bytes(), chunked.reserved_bytes());
            let mut bounded = MagnitudeProduct::new(&left, &right).unwrap();
            assert_eq!(bounded.advance(0, whole.work()).unwrap(), Progress::Pending);
            assert_eq!(bounded.work(), 0);
            assert_eq!(bounded.advance(u64::MAX, whole.work() - 1), Err(ExactWorkError::WorkLimit));
            assert_eq!(bounded.advance(1, whole.work()).unwrap(), expected);
        }
    }

    #[test]
    fn product_logical_reservation_boundaries() {
        // 96 bytes of fixed overhead and three copies of each nonzero input
        // magnitude (input, scratch output, final output reservation).
        let n = (NUMERIC_MEMORY_LIMIT - 96) / 3 - 1;
        assert!(MagnitudeProduct::reservation(n, 1).unwrap() <= NUMERIC_MEMORY_LIMIT);
        assert_eq!(MagnitudeProduct::reservation(n + 1, 1), Err(ExactWorkError::MemoryLimit));
        assert_eq!(MagnitudeProduct::reservation(NUMERIC_MEMORY_LIMIT - 96, 0), Ok(NUMERIC_MEMORY_LIMIT));
        assert_eq!(MagnitudeProduct::reservation(NUMERIC_MEMORY_LIMIT - 95, 0), Err(ExactWorkError::MemoryLimit));
        assert_eq!(MagnitudeProduct::reservation(u64::MAX, 1), Err(ExactWorkError::Overflow));
        let mut product = MagnitudeProduct::new(&255u32.into(), &255u32.into()).unwrap();
        assert_eq!(product.advance(9, 9).unwrap(), Progress::Done(65025u32.into()));
        assert_eq!(product.work(), 9);
    }

    #[test]
    fn deterministic_gcd_work_boundaries_and_resume() {
        let (mut a,mut b)=(BigUint::from(1u32),BigUint::from(1u32));
        while b.bits()<4096 { let next=&a+&b; a=b;b=next; }
        for (left,right) in [(a,b),(BigUint::from(0u32),BigUint::from(5u32)),(BigUint::from(48u32),BigUint::from(18u32)),(BigUint::zero(),BigUint::zero())] {
            let mut whole=SteinGcd::new(left.clone(),right.clone()).unwrap();
            let expected=Progress::Done(left.gcd(&right));
            assert_eq!(whole.advance(u64::MAX,u64::MAX).unwrap(),expected);
            let mut chunked=SteinGcd::new(left,right).unwrap();
            loop {
                let progress=chunked.advance(16_384,u64::MAX).unwrap();
                let record=chunked.checkpoint("input","cost-table").unwrap();
                assert!(SteinGcd::resume(&record,"input","other-cost-table").is_err());
                chunked=SteinGcd::resume(&record,"input","cost-table").unwrap();
                if progress!=Progress::Pending { assert_eq!(progress,expected); break; }
            }
            assert_eq!(whole.work(),chunked.work());
        }
        let mut limited=SteinGcd::new(48u32.into(),18u32.into()).unwrap();
        assert_eq!(limited.advance(0,u64::MAX).unwrap(),Progress::Pending);
        assert_eq!(limited.work(),0);
        assert_eq!(limited.advance(u64::MAX,0),Err(ExactWorkError::WorkLimit));
    }
}
