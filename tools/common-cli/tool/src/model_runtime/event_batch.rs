use ddonirang_core::Fixed64;
use std::collections::BTreeMap;
use ddonirang_lang::model::{ModelDeclaration, ModelEvent};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EventBatchFailure<E> {
    InvalidSchedule,
    InvalidState,
    Charge(E),
    UnknownResetOwner {
        event: usize,
        reset: usize,
    },
    ConflictingReset {
        first: (usize, usize),
        second: (usize, usize),
    },
    InvalidResetCount {
        event: usize,
        expected: usize,
        actual: usize,
    },
    Evaluation {
        event: usize,
        before_event: Vec<Fixed64>,
        cause: E,
    },
}

/// Applies an already selected group in authored order. The evaluator supplies
/// the values of one event; scheduling and the public failure receipt remain
/// the caller's responsibility.
pub(super) fn apply_due_event_resets<E>(
    events: &[ModelEvent],
    due: &[bool],
    owners: &[&ModelDeclaration],
    state: &[Fixed64],
    mut evaluate: impl FnMut(&ModelEvent, &[Fixed64]) -> Result<Vec<Fixed64>, E>,
    mut visit: impl FnMut(usize) -> Result<(), E>,
) -> Result<Vec<Fixed64>, EventBatchFailure<E>> {
    if due.len() != events.len() {
        return Err(EventBatchFailure::InvalidSchedule);
    }
    if owners.len() != state.len() {
        return Err(EventBatchFailure::InvalidState);
    }

    let mut indices=BTreeMap::new();
    for (index,owner) in owners.iter().enumerate() {
        visit(1).map_err(EventBatchFailure::Charge)?;
        indices.entry(owner.name.as_str()).and_modify(|value|*value=None).or_insert(Some(index));
    }
    let mut selected = Vec::new();
    visit(owners.len()).map_err(EventBatchFailure::Charge)?;
    let mut writes = vec![None; owners.len()];
    for (event_index, (event, &is_due)) in events.iter().zip(due).enumerate() {
        visit(1).map_err(EventBatchFailure::Charge)?;
        if !is_due {
            continue;
        }
        let mut targets = Vec::with_capacity(event.resets.len());
        for (reset_index, reset) in event.resets.iter().enumerate() {
            visit(1).map_err(EventBatchFailure::Charge)?;
            let target = match indices.get(reset.target.as_str()) {
                Some(Some(target)) => *target,
                Some(None) => return Err(EventBatchFailure::InvalidState),
                None => return Err(EventBatchFailure::UnknownResetOwner { event: event_index, reset: reset_index }),
            };
            let second = (event_index, reset_index);
            if let Some(first) = writes[target] {
                return Err(EventBatchFailure::ConflictingReset { first, second });
            }
            writes[target] = Some(second);
            targets.push(target);
        }
        selected.push((event_index, event, targets));
    }

    visit(state.len()).map_err(EventBatchFailure::Charge)?;
    let mut candidate = state.to_vec();
    for (event_index, event, targets) in selected {
        visit(1).map_err(EventBatchFailure::Charge)?;
        let values = match evaluate(event, &candidate) {
            Ok(values) => values,
            Err(cause) => return Err(EventBatchFailure::Evaluation { event: event_index, before_event: candidate, cause }),
        };
        if values.len() != targets.len() {
            return Err(EventBatchFailure::InvalidResetCount {
                event: event_index,
                expected: targets.len(),
                actual: values.len(),
            });
        }
        for (target, value) in targets.into_iter().zip(values) {
            visit(1).map_err(EventBatchFailure::Charge)?;
            candidate[target] = value;
        }
    }
    Ok(candidate)
}
