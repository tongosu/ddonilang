use ddonirang_core::Fixed64;
use ddonirang_lang::model::{ModelDeclaration, ModelEvent};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EventBatchFailure<E> {
    InvalidSchedule,
    InvalidState,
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
) -> Result<Vec<Fixed64>, EventBatchFailure<E>> {
    if due.len() != events.len() {
        return Err(EventBatchFailure::InvalidSchedule);
    }
    if owners.len() != state.len() {
        return Err(EventBatchFailure::InvalidState);
    }

    let mut selected = Vec::new();
    let mut writes = vec![None; owners.len()];
    for (event_index, (event, &is_due)) in events.iter().zip(due).enumerate() {
        if !is_due {
            continue;
        }
        let mut targets = Vec::with_capacity(event.resets.len());
        for (reset_index, reset) in event.resets.iter().enumerate() {
            let mut matches = owners.iter().enumerate().filter(|(_, owner)| owner.name == reset.target);
            let Some((target, _)) = matches.next() else {
                return Err(EventBatchFailure::UnknownResetOwner { event: event_index, reset: reset_index });
            };
            if matches.next().is_some() {
                return Err(EventBatchFailure::InvalidState);
            }
            let second = (event_index, reset_index);
            if let Some(first) = writes[target] {
                return Err(EventBatchFailure::ConflictingReset { first, second });
            }
            writes[target] = Some(second);
            targets.push(target);
        }
        selected.push((event_index, event, targets));
    }

    let mut candidate = state.to_vec();
    for (event_index, event, targets) in selected {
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
            candidate[target] = value;
        }
    }
    Ok(candidate)
}
