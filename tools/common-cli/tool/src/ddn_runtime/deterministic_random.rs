use super::*;
use ddonirang_core::bytes::ByteSequence;
use ddonirang_lang::stdlib::builtin_registry as builtin;
use ddonirang_lang::sum_owner::{RNG_FAILURE, RNG_RESULT, RNG_STATE, RNG_STATE_INTERNAL_BRANCH};
use ddonirang_numeric::deterministic_rng::{
    expand_seed_u64, DeterministicRng, RngFailure, RngPosition, SeedBytes32,
};
use ddonirang_numeric::ExactText;

struct State {
    seed: SeedBytes32,
    stream: u64,
    position: RngPosition,
}

impl State {
    fn from_value(value: &Value) -> Result<Self, RngFailure> {
        let invalid = RngFailure::PositionInvalid;
        let Value::SumBranch { owner, branch, payload } = value else {
            return Err(invalid);
        };
        if owner != RNG_STATE || branch != RNG_STATE_INTERNAL_BRANCH || payload.len() != 1 {
            return Err(invalid);
        }
        let Some(Value::Bytes(bytes)) = payload.get("상태") else {
            return Err(invalid);
        };
        let bytes: &[u8; 49] = bytes.as_slice().try_into().map_err(|_| invalid)?;
        let stream = u64::from_le_bytes(bytes[32..40].try_into().map_err(|_| invalid)?);
        let block = u64::from_le_bytes(bytes[40..48].try_into().map_err(|_| invalid)?);
        let position = if bytes[48] == 16 && block == u64::MAX {
            RngPosition::Exhausted
        } else {
            RngPosition::at(block, bytes[48])?
        };
        Ok(Self { seed: SeedBytes32::from_slice(&bytes[..32])?, stream, position })
    }

    fn into_value(self) -> Value {
        let (block, word) = match self.position {
            RngPosition::At { block_counter, word_index } => (block_counter, word_index),
            RngPosition::Exhausted => (u64::MAX, 16),
        };
        let mut bytes = Vec::with_capacity(49);
        bytes.extend(self.seed.into_bytes());
        bytes.extend(self.stream.to_le_bytes());
        bytes.extend(block.to_le_bytes());
        bytes.push(word);
        sum(RNG_STATE, RNG_STATE_INTERNAL_BRANCH, [("상태", Value::Bytes(ByteSequence::new(bytes)))])
    }
}

fn sum<const N: usize>(owner: &str, branch: &str, payload: [(&str, Value); N]) -> Value {
    Value::SumBranch {
        owner: owner.into(), branch: branch.into(),
        payload: payload.into_iter().map(|(pin, value)| (pin.into(), value)).collect(),
    }
}

fn exact(value: &Value) -> Option<BigRational> {
    if matches!(value, Value::Unit(_)) { return None; }
    exact_numeric_from_value(value).ok().flatten().map(|value| value.value)
}

fn integer(value: &Value) -> Option<BigInt> {
    let number = exact(value)?;
    number.is_integer().then(|| number.to_integer())
}

fn integer_value(value: i64) -> Value {
    if let Ok(value) = i32::try_from(value) {
        Value::Fixed64(Fixed64::from_i64(i64::from(value)))
    } else {
        make_big_int_pack_from_bigint(&BigInt::from(value))
    }
}

fn seed(value: &Value) -> Result<SeedBytes32, RngFailure> {
    if let Value::Bytes(bytes) = value {
        return SeedBytes32::from_slice(bytes.as_slice());
    }
    let seed = integer(value).and_then(|n| n.to_u64()).ok_or(RngFailure::InvalidSeedDomain)?;
    Ok(SeedBytes32::new(expand_seed_u64(seed)))
}

fn exact_text(value: &Value) -> Result<ExactText, RngFailure> {
    let number = exact(value).ok_or(RngFailure::GridInvalid)?;
    Ok(ExactText { num: number.numer().to_string(), den: number.denom().to_string(), kind: None })
}

fn draw(rng: &mut DeterministicRng, name: &str, pins: &[Value], budget: u64) -> Result<Value, RngFailure> {
    use RngFailure::{BoundExceeded, BoundInvalid, ChoiceEmpty, GridInvalid};
    match (name, pins) {
        (builtin::결정난수_범위정수, [min, max]) => {
            let lo = integer(min).and_then(|n| n.to_i64()).ok_or(BoundInvalid)?;
            let hi = integer(max).and_then(|n| n.to_i64()).ok_or(BoundInvalid)?;
            if lo > hi { return Err(BoundInvalid); }
            let width = u64::try_from(i128::from(hi) - i128::from(lo) + 1).map_err(|_| BoundExceeded)?;
            let sample = rng.bounded_integer(width, budget)?;
            Ok(integer_value(lo.checked_add(i64::from(sample.value)).ok_or(BoundExceeded)?))
        }
        (builtin::결정난수_참거짓, []) => Ok(Value::Bool(rng.sample_bool(budget)?.value)),
        (builtin::결정난수_하나뽑기, [Value::List(items)]) => Ok(rng.choose(items, budget)?.value),
        (builtin::결정난수_하나뽑기, [_]) => Err(ChoiceEmpty),
        (builtin::결정난수_섞기, [Value::List(items)]) => Ok(Value::List(rng.shuffle(items, budget)?.value)),
        (builtin::결정난수_눈금값, [start, step, count]) => {
            let count = integer(count).and_then(|n| n.to_u64()).ok_or(GridInvalid)?;
            let sample = rng.exact_grid_by_step(&exact_text(start)?, &exact_text(step)?, count, budget)?;
            let num = sample.value.num.parse::<BigInt>().map_err(|_| GridInvalid)?;
            let den = sample.value.den.parse::<BigInt>().map_err(|_| GridInvalid)?;
            Ok(make_rational_pack_from_big_rational(&BigRational::new(num, den)))
        }
        _ => Err(BoundInvalid),
    }
}

impl EvalContext<'_> {
    pub(super) fn deterministic_random(&self, name: &str, args: &[Value]) -> Result<Value, EvalError> {
        let making = name == builtin::결정난수_만들기;
        let result_type = if making { RNG_STATE } else { RNG_RESULT };
        let (budget, arguments) = args.split_last().ok_or_else(|| "E_CALL_ARGUMENT_COUNT: 결정난수 예산이 필요합니다".to_owned())?;
        let budget = integer(budget).and_then(|n| n.to_u64()).filter(|n| *n > 0);
        if let Some(budget) = budget.filter(|_| !making) {
            // Bound runtime work even if rejected words are not published.
            self.work_cost.borrow_mut().charge_element_visits(usize::try_from(budget).unwrap_or(usize::MAX))?;
        }
        let result = (|| {
            let budget = budget.ok_or(RngFailure::ResourceCeilingRequired)?;
            if making {
                let [seed_value, stream] = arguments else { return Err(RngFailure::InvalidSeedDomain); };
                let stream = integer(stream).and_then(|n| n.to_u64()).ok_or(RngFailure::InvalidSeedDomain)?;
                return Ok(State { seed: seed(seed_value)?, stream, position: RngPosition::start() }.into_value());
            }
            let (input, pins) = arguments.split_first().ok_or(RngFailure::PositionInvalid)?;
            let mut state = State::from_value(input)?;
            let mut rng = DeterministicRng::from_seed_bytes_at(state.seed, state.stream, state.position);
            let value = draw(&mut rng, name, pins, budget)?;
            state.position = rng.position();
            Ok(sum(RNG_RESULT, "표본", [("값", value), ("난수", state.into_value())]))
        })();
        match result {
            Ok(value) => data_text::builtin_result_value(result_type, RNG_FAILURE, true, value),
            Err(error) => data_text::builtin_result_value(result_type, RNG_FAILURE, false,
                sum(RNG_FAILURE, "실패", [("코드", Value::String(error.identity().into()))])),
        }
    }
}
