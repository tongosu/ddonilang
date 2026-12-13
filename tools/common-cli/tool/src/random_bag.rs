//! The existing compatibility bag, using the shared SplitMix64 state step.
use ddonirang_core::deterministic_mix::splitmix64_next;
use std::num::ParseIntError;

pub fn format_state(state: u64) -> String {
    format!("0x{state:016x}")
}

pub fn parse_state(text: &str) -> Result<u64, ParseIntError> {
    if let Some(hex) = text.strip_prefix("0x") {
        u64::from_str_radix(hex, 16)
    } else {
        text.parse()
    }
}

pub fn draw<T: Clone>(
    original: &[T],
    remaining: &mut Vec<T>,
    state: u64,
) -> Option<(u64, T)> {
    if original.is_empty() {
        return None;
    }
    if remaining.is_empty() {
        remaining.extend_from_slice(original);
    }
    let (next_state, sample) = splitmix64_next(state);
    let index = (sample % remaining.len() as u64) as usize;
    Some((next_state, remaining.remove(index)))
}

pub fn preview<T, E>(
    mut bag: T,
    count: i64,
    mut draw_once: impl FnMut(&T) -> Result<(T, T), E>,
) -> Result<Vec<T>, E> {
    let mut values = Vec::new();
    for _ in 0..count {
        let (value, next_bag) = draw_once(&bag)?;
        values.push(value);
        bag = next_bag;
    }
    Ok(values)
}
