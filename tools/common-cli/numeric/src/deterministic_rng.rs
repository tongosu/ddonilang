use num_bigint::BigInt;
use num_rational::BigRational;
use sha2::{Digest, Sha256};

use crate::{exact_ratio, exact_text_from_ratio, ExactText};

pub const PROFILE_ID: &str = "DDN-RNG-v1/ChaCha12";
pub const SEED_U64_DOMAIN: &[u8; 20] = b"DDN-RNG-v1/seed-u64\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RngFailure {
    InvalidSeedDomain,
    PositionInvalid,
    PositionExhausted,
    ResourceCeilingRequired,
    ResourceCeilingExhausted,
    BoundInvalid,
    BoundExceeded,
    ChoiceEmpty,
    GridInvalid,
}

impl RngFailure {
    pub const fn identity(self) -> &'static str {
        match self {
            Self::InvalidSeedDomain => "rng.invalid_seed_domain",
            Self::PositionInvalid => "rng.position_invalid",
            Self::PositionExhausted => "rng.position_exhausted",
            Self::ResourceCeilingRequired => "rng.resource_ceiling_required",
            Self::ResourceCeilingExhausted => "rng.resource_ceiling_exhausted",
            Self::BoundInvalid => "rng.bound_invalid",
            Self::BoundExceeded => "rng.bound_exceeded",
            Self::ChoiceEmpty => "rng.choice_empty",
            Self::GridInvalid => "rng.grid_invalid",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeedBytes32([u8; 32]);

impl SeedBytes32 {
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Self, RngFailure> {
        let exact: [u8; 32] = bytes
            .try_into()
            .map_err(|_| RngFailure::InvalidSeedDomain)?;
        Ok(Self(exact))
    }

    pub const fn into_bytes(self) -> [u8; 32] {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RngPosition {
    At { block_counter: u64, word_index: u8 },
    Exhausted,
}

impl RngPosition {
    pub const fn start() -> Self {
        Self::At {
            block_counter: 0,
            word_index: 0,
        }
    }

    pub fn at(block_counter: u64, word_index: u8) -> Result<Self, RngFailure> {
        if word_index > 15 {
            return Err(RngFailure::PositionInvalid);
        }
        Ok(Self::At {
            block_counter,
            word_index,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeterministicRng {
    seed: SeedBytes32,
    stream: u64,
    position: RngPosition,
}

/// Receipt-ready observation of one sampling operation. It is only returned
/// after the operation commits its resulting position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SamplingReceipt<T> {
    pub value: T,
    pub starting_position: RngPosition,
    pub ending_position: RngPosition,
    pub words_consumed: u64,
    pub word_budget: u64,
}

impl DeterministicRng {
    pub fn from_seed_u64(seed: u64, stream: u64) -> Self {
        Self::from_seed_u64_at(seed, stream, RngPosition::start())
    }

    pub fn from_seed_u64_at(seed: u64, stream: u64, position: RngPosition) -> Self {
        Self {
            seed: SeedBytes32::new(expand_seed_u64(seed)),
            stream,
            position,
        }
    }

    pub fn from_seed_bytes(seed: SeedBytes32, stream: u64) -> Self {
        Self::from_seed_bytes_at(seed, stream, RngPosition::start())
    }

    pub fn from_seed_bytes_at(seed: SeedBytes32, stream: u64, position: RngPosition) -> Self {
        Self {
            seed,
            stream,
            position,
        }
    }

    pub const fn position(&self) -> RngPosition {
        self.position
    }

    pub fn raw_word(&mut self, word_budget: u64) -> Result<u32, RngFailure> {
        let words = self.raw_words(1, word_budget)?;
        Ok(words[0])
    }

    pub fn raw_bytes_le(&mut self, count: usize, word_budget: u64) -> Result<Vec<u8>, RngFailure> {
        let words = self.raw_words(count, word_budget)?;
        Ok(words
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>())
    }

    /// Samples one Boolean from exactly one raw word. There is no bit
    /// reservoir: each call advances by one word on success.
    pub fn sample_bool(&mut self, word_budget: u64) -> Result<SamplingReceipt<bool>, RngFailure> {
        self.transactional_sampling(word_budget, |cursor| Ok(cursor.next_word()? & 1 == 1))
    }

    /// Samples uniformly from `0..n` using the exact DDN-RNG-v1 rejection
    /// threshold. Rejected words are consumed by the operation but are not
    /// published if the operation ultimately fails.
    pub fn bounded_integer(
        &mut self,
        n: u64,
        word_budget: u64,
    ) -> Result<SamplingReceipt<u32>, RngFailure> {
        self.transactional_sampling(word_budget, |cursor| cursor.bounded(n))
    }

    pub fn choose<T: Clone>(
        &mut self,
        items: &[T],
        word_budget: u64,
    ) -> Result<SamplingReceipt<T>, RngFailure> {
        if items.is_empty() {
            return Err(RngFailure::ChoiceEmpty);
        }
        let length = u64::try_from(items.len()).map_err(|_| RngFailure::BoundExceeded)?;
        self.transactional_sampling(word_budget, |cursor| {
            let index = cursor.bounded(length)? as usize;
            Ok(items[index].clone())
        })
    }

    /// Copies and shuffles in the required descending Fisher-Yates order.
    pub fn shuffle<T: Clone>(
        &mut self,
        items: &[T],
        word_budget: u64,
    ) -> Result<SamplingReceipt<Vec<T>>, RngFailure> {
        let length = u64::try_from(items.len()).map_err(|_| RngFailure::BoundExceeded)?;
        if length > u64::from(u32::MAX) + 1 {
            return Err(RngFailure::BoundExceeded);
        }
        self.transactional_sampling(word_budget, |cursor| {
            let mut result = items.to_vec();
            for index in (1..result.len()).rev() {
                let swap_index = cursor.bounded(index as u64 + 1)? as usize;
                result.swap(index, swap_index);
            }
            Ok(result)
        })
    }

    /// Chooses an exact rational point on an inclusive, evenly spaced grid.
    /// The existing exact-numeric owner is used for admission and result
    /// canonicalization; no host float participates.
    pub fn exact_grid(
        &mut self,
        start: &ExactText,
        end: &ExactText,
        count: u64,
        word_budget: u64,
    ) -> Result<SamplingReceipt<ExactText>, RngFailure> {
        Self::validate_grid_count(count)?;
        let start = exact_ratio(start).map_err(|_| RngFailure::GridInvalid)?;
        let end = exact_ratio(end).map_err(|_| RngFailure::GridInvalid)?;
        let step = if count == 1 {
            BigRational::from_integer(BigInt::from(0))
        } else {
            (end - &start) / BigInt::from(count - 1)
        };
        self.sample_exact_grid(start, step, count, word_budget)
    }

    /// Samples one of `count` exact points `start + index * step`.
    /// The step is signed and can be zero; equal points still consume a sample.
    pub fn exact_grid_by_step(
        &mut self,
        start: &ExactText,
        step: &ExactText,
        count: u64,
        word_budget: u64,
    ) -> Result<SamplingReceipt<ExactText>, RngFailure> {
        Self::validate_grid_count(count)?;
        let start = exact_ratio(start).map_err(|_| RngFailure::GridInvalid)?;
        let step = exact_ratio(step).map_err(|_| RngFailure::GridInvalid)?;
        self.sample_exact_grid(start, step, count, word_budget)
    }

    fn validate_grid_count(count: u64) -> Result<(), RngFailure> {
        match count {
            0 => Err(RngFailure::BoundInvalid),
            count if count > u64::from(u32::MAX) + 1 => Err(RngFailure::BoundExceeded),
            _ => Ok(()),
        }
    }

    fn sample_exact_grid(
        &mut self,
        start: BigRational,
        step: BigRational,
        count: u64,
        word_budget: u64,
    ) -> Result<SamplingReceipt<ExactText>, RngFailure> {
        self.transactional_sampling(word_budget, |cursor| {
            let index = cursor.bounded(count)?;
            let value = start + step * BigInt::from(index);
            Ok(exact_text_from_ratio(value, None))
        })
    }

    fn transactional_sampling<T>(
        &mut self,
        word_budget: u64,
        operation: impl FnOnce(&mut SamplingCursor) -> Result<T, RngFailure>,
    ) -> Result<SamplingReceipt<T>, RngFailure> {
        if word_budget == 0 {
            return Err(RngFailure::ResourceCeilingRequired);
        }
        let starting_position = self.position;
        let mut trial = self.clone();
        let mut cursor = SamplingCursor {
            rng: &mut trial,
            word_budget,
            words_consumed: 0,
        };
        let value = operation(&mut cursor)?;
        let words_consumed = cursor.words_consumed;
        drop(cursor);
        let receipt = SamplingReceipt {
            value,
            starting_position,
            ending_position: trial.position,
            words_consumed,
            word_budget,
        };
        *self = trial;
        Ok(receipt)
    }

    /// Produces raw words transactionally: failures leave the public position unchanged.
    pub fn raw_words(&mut self, count: usize, word_budget: u64) -> Result<Vec<u32>, RngFailure> {
        if word_budget == 0 {
            return Err(RngFailure::ResourceCeilingRequired);
        }
        if (count as u128) > (word_budget as u128) {
            return Err(RngFailure::ResourceCeilingExhausted);
        }

        let ending_position = advance_position(self.position, count as u128)?;
        let mut cursor = self.position;
        let mut words = Vec::with_capacity(count);
        let mut cached_counter = None;
        let mut cached_block = [0u32; 16];

        for _ in 0..count {
            let RngPosition::At {
                block_counter,
                word_index,
            } = cursor
            else {
                return Err(RngFailure::PositionExhausted);
            };

            if cached_counter != Some(block_counter) {
                cached_block = chacha12_block(self.seed.into_bytes(), block_counter, self.stream);
                cached_counter = Some(block_counter);
            }
            words.push(cached_block[word_index as usize]);
            cursor = advance_position(cursor, 1)?;
        }

        debug_assert_eq!(cursor, ending_position);
        self.position = ending_position;
        Ok(words)
    }
}

struct SamplingCursor<'a> {
    rng: &'a mut DeterministicRng,
    word_budget: u64,
    words_consumed: u64,
}

impl SamplingCursor<'_> {
    fn next_word(&mut self) -> Result<u32, RngFailure> {
        if self.words_consumed == self.word_budget {
            return Err(RngFailure::ResourceCeilingExhausted);
        }
        let remaining = self.word_budget - self.words_consumed;
        let word = self.rng.raw_word(remaining)?;
        self.words_consumed += 1;
        Ok(word)
    }

    fn bounded(&mut self, n: u64) -> Result<u32, RngFailure> {
        if n == 0 {
            return Err(RngFailure::BoundInvalid);
        }
        const U32_DOMAIN: u64 = 4_294_967_296;
        if n > U32_DOMAIN {
            return Err(RngFailure::BoundExceeded);
        }
        if n == U32_DOMAIN {
            return Ok(self.next_word()?);
        }
        let limit = (U32_DOMAIN / n) * n;
        loop {
            let word = self.next_word()?;
            if u64::from(word) < limit {
                return Ok((u64::from(word) % n) as u32);
            }
        }
    }
}

pub fn expand_seed_u64(seed: u64) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(SEED_U64_DOMAIN);
    hasher.update(seed.to_le_bytes());
    hasher.finalize().into()
}

pub fn chacha12_block(seed: [u8; 32], counter: u64, stream: u64) -> [u32; 16] {
    let mut initial = [0u32; 16];
    initial[0..4].copy_from_slice(&[0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574]);
    for (index, bytes) in seed.chunks_exact(4).enumerate() {
        initial[index + 4] = u32::from_le_bytes(bytes.try_into().expect("four-byte seed chunk"));
    }
    initial[12] = counter as u32;
    initial[13] = (counter >> 32) as u32;
    initial[14] = stream as u32;
    initial[15] = (stream >> 32) as u32;

    let mut working = initial;
    for _ in 0..6 {
        quarter_round(&mut working, 0, 4, 8, 12);
        quarter_round(&mut working, 1, 5, 9, 13);
        quarter_round(&mut working, 2, 6, 10, 14);
        quarter_round(&mut working, 3, 7, 11, 15);
        quarter_round(&mut working, 0, 5, 10, 15);
        quarter_round(&mut working, 1, 6, 11, 12);
        quarter_round(&mut working, 2, 7, 8, 13);
        quarter_round(&mut working, 3, 4, 9, 14);
    }
    for (word, original) in working.iter_mut().zip(initial) {
        *word = word.wrapping_add(original);
    }
    working
}

fn advance_position(position: RngPosition, count: u128) -> Result<RngPosition, RngFailure> {
    if count == 0 {
        return Ok(position);
    }
    let RngPosition::At {
        block_counter,
        word_index,
    } = position
    else {
        return Err(RngFailure::PositionExhausted);
    };
    if word_index > 15 {
        return Err(RngFailure::PositionInvalid);
    }

    const TOTAL_WORDS: u128 = (u64::MAX as u128 + 1) * 16;
    let start = block_counter as u128 * 16 + word_index as u128;
    let end = start + count;
    if end > TOTAL_WORDS {
        return Err(RngFailure::PositionExhausted);
    }
    if end == TOTAL_WORDS {
        return Ok(RngPosition::Exhausted);
    }
    Ok(RngPosition::At {
        block_counter: (end / 16) as u64,
        word_index: (end % 16) as u8,
    })
}

fn quarter_round(state: &mut [u32; 16], ai: usize, bi: usize, ci: usize, di: usize) {
    let (mut a, mut b, mut c, mut d) = (state[ai], state[bi], state[ci], state[di]);
    a = a.wrapping_add(b);
    d = (d ^ a).rotate_left(16);
    c = c.wrapping_add(d);
    b = (b ^ c).rotate_left(12);
    a = a.wrapping_add(b);
    d = (d ^ a).rotate_left(8);
    c = c.wrapping_add(d);
    b = (b ^ c).rotate_left(7);
    state[ai] = a;
    state[bi] = b;
    state[ci] = c;
    state[di] = d;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED_42: [u8; 32] = [
        0xad, 0x47, 0x37, 0xdd, 0x23, 0x93, 0x74, 0x2a, 0x75, 0x01, 0xd6, 0x59, 0x03, 0x01, 0xf9,
        0x66, 0x20, 0xa9, 0xe4, 0x75, 0xf6, 0x97, 0x05, 0x9a, 0x47, 0xb7, 0x10, 0x9f, 0x99, 0x4e,
        0x03, 0x95,
    ];

    #[test]
    fn seed_u64_domain_and_expansion_are_exact() {
        assert_eq!(SEED_U64_DOMAIN.len(), 20);
        assert_eq!(expand_seed_u64(42), SEED_42);
    }

    #[test]
    fn source_owner_raw_vectors_match() {
        let mut byte_stream = DeterministicRng::from_seed_u64(42, 0);
        assert_eq!(
            hex(&byte_stream.raw_bytes_le(16, 16).expect("V-RNG-01 bytes")),
            "a0a1ee067d4c2996fe6fb2748a98e2d4eff929e1820e56eff63cbae7c85a4596\
             f21fe7b0f2a8954e8b19efe8dca981fc59aa8724dff771c7a1a40c36cdd3a1e2"
                .replace(' ', "")
        );

        let mut zero_stream = DeterministicRng::from_seed_u64(42, 0);
        assert_eq!(
            zero_stream.raw_words(16, 16).expect("V-RNG-01"),
            [
                0x06ee_a1a0,
                0x9629_4c7d,
                0x74b2_6ffe,
                0xd4e2_988a,
                0xe129_f9ef,
                0xef56_0e82,
                0xe7ba_3cf6,
                0x9645_5ac8,
                0xb0e7_1ff2,
                0x4e95_a8f2,
                0xe8ef_198b,
                0xfc81_a9dc,
                0x2487_aa59,
                0xc771_f7df,
                0x360c_a4a1,
                0xe2a1_d3cd,
            ]
        );
        assert_eq!(
            zero_stream.position(),
            RngPosition::At {
                block_counter: 1,
                word_index: 0
            }
        );

        let mut stream_one = DeterministicRng::from_seed_u64(42, 1);
        assert_eq!(
            stream_one.raw_words(4, 4).expect("V-RNG-02"),
            [0xdb57_7433, 0x1c5b_d102, 0xcb2e_239c, 0x54eb_2f47]
        );

        let position = RngPosition::at(7, 0).expect("valid position");
        let mut counter_stream =
            DeterministicRng::from_seed_u64_at(42, 0x0102_0304_0506_0708, position);
        assert_eq!(
            counter_stream.raw_words(4, 4).expect("V-RNG-03"),
            [0x584b_acf0, 0x1210_1616, 0x25a0_d94d, 0x15bb_96c7]
        );

        let mut bytes = [0u8; 32];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let mut byte_seed = DeterministicRng::from_seed_bytes(SeedBytes32::new(bytes), 0);
        assert_eq!(
            byte_seed.raw_words(4, 4).expect("V-RNG-04A"),
            [0xfff9_31f2, 0x5ec6_7ad1, 0x25f3_0544, 0xaa40_e9d7]
        );
    }

    #[test]
    fn terminal_word_is_consumed_once_without_wrap() {
        let position = RngPosition::at(u64::MAX, 15).expect("terminal word position");
        let mut rng = DeterministicRng::from_seed_u64_at(42, 0, position);
        assert_eq!(rng.raw_word(1).expect("terminal word"), 0x424d_fd61);
        assert_eq!(rng.position(), RngPosition::Exhausted);
        assert_eq!(rng.raw_word(1), Err(RngFailure::PositionExhausted));
        assert_eq!(rng.position(), RngPosition::Exhausted);
    }

    #[test]
    fn failures_publish_neither_words_nor_position() {
        let position = RngPosition::at(u64::MAX, 15).expect("terminal word position");
        let mut rng = DeterministicRng::from_seed_u64_at(42, 0, position);
        assert_eq!(rng.raw_words(2, 2), Err(RngFailure::PositionExhausted));
        assert_eq!(rng.position(), position);
        assert_eq!(
            rng.raw_words(1, 0),
            Err(RngFailure::ResourceCeilingRequired)
        );
        assert_eq!(rng.position(), position);
        assert_eq!(
            rng.raw_words(2, 1),
            Err(RngFailure::ResourceCeilingExhausted)
        );
        assert_eq!(rng.position(), position);
    }

    #[test]
    fn seed_bytes32_rejects_every_non_exact_length() {
        assert_eq!(
            SeedBytes32::from_slice(&[0u8; 31]),
            Err(RngFailure::InvalidSeedDomain)
        );
        assert_eq!(
            SeedBytes32::from_slice(&[0u8; 33]),
            Err(RngFailure::InvalidSeedDomain)
        );
        assert_eq!(
            RngFailure::InvalidSeedDomain.identity(),
            "rng.invalid_seed_domain"
        );
    }

    #[test]
    fn sampling_v_rng_04_consumption_is_exact() {
        let mut rng = DeterministicRng::from_seed_u64(42, 0);
        let boolean = rng.sample_bool(4).expect("bool");
        assert!(!boolean.value);
        assert_eq!(boolean.words_consumed, 1);
        assert_eq!(boolean.ending_position, RngPosition::at(0, 1).unwrap());

        let ten = rng.bounded_integer(10, 3).expect("bounded 10");
        let five = rng.bounded_integer(5, 2).expect("bounded 5");
        let four = rng.bounded_integer(4, 1).expect("bounded 4");
        assert_eq!((ten.value, five.value, four.value), (7, 4, 2));
        assert_eq!(rng.position(), RngPosition::at(0, 4).unwrap());
    }

    #[test]
    fn rejection_consumes_the_rejected_word_and_commits_once() {
        let start = RngPosition::at(0, 1).unwrap();
        let mut rng = DeterministicRng::from_seed_u64_at(42, 0, start);
        let receipt = rng
            .bounded_integer(2_147_483_649, 2)
            .expect("one rejected word then acceptance");
        assert_eq!(receipt.value, 1_957_851_134);
        assert_eq!(receipt.words_consumed, 2);
        assert_eq!(receipt.ending_position, RngPosition::at(0, 3).unwrap());
        assert_eq!(rng.position(), receipt.ending_position);
    }

    #[test]
    fn rejection_budget_failure_preserves_original_position() {
        let start = RngPosition::at(0, 1).unwrap();
        let mut rng = DeterministicRng::from_seed_u64_at(42, 0, start);
        assert_eq!(
            rng.bounded_integer(2_147_483_649, 1),
            Err(RngFailure::ResourceCeilingExhausted)
        );
        assert_eq!(rng.position(), start);
    }

    #[test]
    fn rejection_threshold_is_strict_at_the_exact_limit() {
        let start = RngPosition::at(0, 1).unwrap();
        let mut rng = DeterministicRng::from_seed_u64_at(42, 0, start);
        let receipt = rng
            .bounded_integer(0x9629_4c7d, 2)
            .expect("the equality word is rejected, then the next is accepted");
        assert_eq!(receipt.value, 0x74b2_6ffe);
        assert_eq!(receipt.words_consumed, 2);
        assert_eq!(receipt.ending_position, RngPosition::at(0, 3).unwrap());
    }

    #[test]
    fn admitted_bounds_cover_one_power_of_two_and_full_u32_domain() {
        let mut rng = DeterministicRng::from_seed_u64(42, 0);
        let only = rng.bounded_integer(1, 1).expect("bound one");
        assert_eq!(only.value, 0);
        assert_eq!(only.words_consumed, 1);

        let power_of_two = rng.bounded_integer(4, 1).expect("power of two");
        assert_eq!(power_of_two.value, 1);
        assert_eq!(power_of_two.words_consumed, 1);

        let full_domain = rng
            .bounded_integer(u64::from(u32::MAX) + 1, 1)
            .expect("full u32 domain");
        assert_eq!(full_domain.value, 0x74b2_6ffe);
        assert_eq!(full_domain.words_consumed, 1);
        assert_eq!(
            rng.bounded_integer(u64::from(u32::MAX) + 2, 1),
            Err(RngFailure::BoundExceeded)
        );
    }

    #[test]
    fn choice_and_descending_shuffle_match_source_owner_vectors() {
        let mut choice_rng = DeterministicRng::from_seed_u64(42, 0);
        let choice = choice_rng.choose(&["가", "나", "다", "라"], 1).unwrap();
        assert_eq!(choice.value, "가");
        assert_eq!(choice.words_consumed, 1);

        let mut rng = DeterministicRng::from_seed_u64(42, 0);
        let shuffled = rng.shuffle(&["가", "나", "다", "라"], 3).unwrap();
        assert_eq!(shuffled.value, ["나", "라", "다", "가"]);
        assert_eq!(shuffled.words_consumed, 3);
        assert_eq!(shuffled.ending_position, RngPosition::at(0, 3).unwrap());
    }

    #[test]
    fn choice_and_shuffle_edge_cases_preserve_exact_consumption() {
        let mut choice_rng = DeterministicRng::from_seed_u64(42, 0);
        let choice = choice_rng.choose(&["only"], 1).expect("single choice");
        assert_eq!(choice.value, "only");
        assert_eq!(choice.words_consumed, 1);

        let mut empty_rng = DeterministicRng::from_seed_u64(42, 0);
        let empty = empty_rng.shuffle::<u8>(&[], 1).expect("empty shuffle");
        assert!(empty.value.is_empty());
        assert_eq!(empty.words_consumed, 0);
        assert_eq!(empty.ending_position, RngPosition::start());

        let mut single_rng = DeterministicRng::from_seed_u64(42, 0);
        let single = single_rng.shuffle(&[9u8], 1).expect("single shuffle");
        assert_eq!(single.value, [9]);
        assert_eq!(single.words_consumed, 0);

        let mut pair_rng = DeterministicRng::from_seed_u64(42, 0);
        let pair = pair_rng.shuffle(&[0u8, 1], 1).expect("pair shuffle");
        assert_eq!(pair.value, [1, 0]);
        assert_eq!(pair.words_consumed, 1);
    }

    #[test]
    fn exact_grid_is_rational_and_matches_v_rng_05b() {
        let start = ExactText {
            num: "0".to_string(),
            den: "1".to_string(),
            kind: Some("큰바른수".to_string()),
        };
        let end = ExactText {
            num: "10".to_string(),
            den: "1".to_string(),
            kind: Some("큰바른수".to_string()),
        };
        let mut rng = DeterministicRng::from_seed_u64(42, 0);
        let receipt = rng.exact_grid(&start, &end, 5, 1).unwrap();
        assert_eq!(receipt.value.num, "0");
        assert_eq!(receipt.value.den, "1");
        assert_eq!(receipt.words_consumed, 1);

        let mut one_point_rng = DeterministicRng::from_seed_u64(42, 0);
        let one_point = one_point_rng.exact_grid(&end, &start, 1, 1).unwrap();
        assert_eq!(one_point.value.num, "10");
        assert_eq!(one_point.value.den, "1");
        assert_eq!(one_point.words_consumed, 1);

        let mut reverse_rng =
            DeterministicRng::from_seed_u64_at(42, 0, RngPosition::at(0, 3).unwrap());
        let reverse = reverse_rng.exact_grid(&end, &start, 4, 1).unwrap();
        assert_eq!(reverse.value.num, "10");
        assert_eq!(reverse.value.den, "3");
    }

    #[test]
    fn exact_grid_by_step_matches_endpoint_receipts() {
        let start = crate::normalize_rational_text("10", "1", None).unwrap();
        let end = crate::normalize_rational_text("0", "1", None).unwrap();
        let step = crate::normalize_rational_text("-10", "3", None).unwrap();
        let position = RngPosition::at(0, 3).unwrap();
        let mut endpoint_rng = DeterministicRng::from_seed_u64_at(42, 0, position);
        let mut step_rng = endpoint_rng.clone();

        let endpoint = endpoint_rng.exact_grid(&start, &end, 4, 1).unwrap();
        let stepped = step_rng.exact_grid_by_step(&start, &step, 4, 1).unwrap();
        assert_eq!(stepped, endpoint);
        assert_eq!(stepped.value.num, "10");
        assert_eq!(stepped.value.den, "3");
        assert_eq!(step_rng.position(), endpoint_rng.position());
    }

    #[test]
    fn exact_grid_by_step_rejection_is_transactional_even_for_equal_points() {
        let start = crate::normalize_rational_text("-1", "3", None).unwrap();
        let zero = crate::normalize_rational_text("0", "1", None).unwrap();
        let position = RngPosition::at(0, 1).unwrap();
        let mut rng = DeterministicRng::from_seed_u64_at(42, 0, position);
        let count = 2_147_483_649;

        assert_eq!(
            rng.exact_grid_by_step(&start, &zero, count, 0),
            Err(RngFailure::ResourceCeilingRequired)
        );
        assert_eq!(
            rng.exact_grid_by_step(&start, &zero, count, 1),
            Err(RngFailure::ResourceCeilingExhausted)
        );
        assert_eq!(rng.position(), position);

        let receipt = rng.exact_grid_by_step(&start, &zero, count, 2).unwrap();
        assert_eq!(receipt.value, start);
        assert_eq!(receipt.words_consumed, 2);
        assert_eq!(receipt.ending_position, RngPosition::at(0, 3).unwrap());
    }

    #[test]
    fn sampling_failures_do_not_publish_a_new_position() {
        let start = RngPosition::at(0, 0).unwrap();
        let mut rng = DeterministicRng::from_seed_u64_at(42, 0, start);
        assert_eq!(rng.bounded_integer(0, 1), Err(RngFailure::BoundInvalid));
        assert_eq!(rng.choose::<u8>(&[], 1), Err(RngFailure::ChoiceEmpty));
        assert_eq!(
            rng.shuffle::<u8>(&[], 0),
            Err(RngFailure::ResourceCeilingRequired)
        );
        let invalid = ExactText {
            num: "1".to_string(),
            den: "0".to_string(),
            kind: None,
        };
        let valid = ExactText {
            num: "2".to_string(),
            den: "1".to_string(),
            kind: None,
        };
        assert_eq!(
            rng.exact_grid(&invalid, &valid, 2, 1),
            Err(RngFailure::GridInvalid)
        );
        assert_eq!(rng.position(), start);
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}
