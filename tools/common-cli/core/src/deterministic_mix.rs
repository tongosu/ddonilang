//! Shared SplitMix64 step for the existing compatibility runtime and simulations.

pub fn splitmix64_next(state: u64) -> (u64, u64) {
    let next_state = state.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = next_state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    (next_state, z ^ (z >> 31))
}

pub(crate) fn splitmix64(state: u64) -> u64 {
    splitmix64_next(state).1
}

/// SplitMix64 finalizer: every state maps to exactly one other state.
const fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The generator state a madi starts from. This is the only rule that combines
/// a run's seed with a madi; every execution, resume and check path calls it.
/// Distinct madis of one seed always start from distinct states, and the madi
/// multiplier differs from the generator step so consecutive madis do not
/// replay each other's later draws.
pub const fn tick_seed(seed: u64, madi: u64) -> u64 {
    mix(mix(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(madi.wrapping_mul(0xD1B5_4A32_D192_ED03)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn first_draws(seed: u64, madis: u64) -> BTreeSet<u64> {
        (0..madis).map(|madi| splitmix64(tick_seed(seed, madi))).collect()
    }

    #[test]
    fn tick_seed_known_vector() {
        for (seed, expected) in [
            (0u64, [276, 853, 32, 784]),
            (1u64, [980, 725, 199, 235]),
            (2u64, [764, 880, 188, 973]),
            (3u64, [518, 629, 197, 348]),
        ] {
            let actual = std::array::from_fn(|madi| splitmix64(tick_seed(seed, madi as u64)) % 1000);
            assert_eq!(actual, expected, "seed {seed}");
        }
    }

    #[test]
    fn small_seeds_do_not_share_a_sample() {
        for madis in [4, 64, 1024] {
            for a in 0..4 {
                for b in 0..a {
                    assert!(first_draws(a, madis).is_disjoint(&first_draws(b, madis)), "{a} {b} {madis}");
                }
            }
        }
    }

    #[test]
    fn later_draws_do_not_reappear_in_following_madis() {
        for seed in 0..4 {
            let mut seen = BTreeSet::new();
            for madi in 0..512 {
                let mut state = tick_seed(seed, madi);
                for _ in 0..4 {
                    let (next, value) = splitmix64_next(state);
                    assert!(seen.insert(value), "seed {seed} madi {madi}");
                    state = next;
                }
            }
        }
    }
}
