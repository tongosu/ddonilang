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
