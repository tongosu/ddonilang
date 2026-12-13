use ddonirang_lang::{
    state_machine_spec::{Action, NameSite, StateMachineSpec},
    CanonProgram, NodeId, SeedDef, SeedKind, Span, TopLevelItem, TypeRef,
};

use crate::{function_call_graph::FunctionGraphs, numeric_constraint_plan::NumericConstraintPlan};

#[derive(Debug, Clone)]
pub(crate) struct BoundTransition {
    from: usize,
    to: usize,
    event: NodeId,
    payload: (String, TypeRef),
    guard: NodeId,
    guard_span: Span,
    action: BoundAction,
}

#[derive(Debug, Clone)]
enum BoundAction {
    None,
    Callable(NodeId),
    QuotedPlan,
}

#[derive(Debug)]
pub(crate) struct BindingError {
    pub span: Span,
    pub code: &'static str,
    pub message: String,
}

fn error(site: &NameSite, code: &'static str, message: &str) -> BindingError {
    BindingError { span: site.span, code, message: message.to_owned() }
}

fn unique_definition<'a>(program: &'a CanonProgram, spelling: &str) -> Option<&'a SeedDef> {
    let mut candidates = program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed)
        .filter(|seed| seed.canonical_name == spelling);
    let definition = candidates.next()?;
    candidates.next().is_none().then_some(definition)
}

fn accepts_payload(seed: &SeedDef, payload: &TypeRef) -> bool {
    seed.type_params.is_empty() && seed.body.is_some() && match seed.params.as_slice() {
        [] => true,
        [pin] => &pin.type_ref == payload && !pin.optional && pin.default_value.is_none(),
        _ => false,
    }
}

pub(crate) fn bind(
    program: &CanonProgram, spec: &StateMachineSpec, shadowed: impl Fn(&str) -> bool,
) -> Result<Vec<BoundTransition>, BindingError> {
    let mut transitions = Vec::with_capacity(spec.transitions().len());
    for row in spec.transitions() {
        let event = unique_definition(program, &row.event().spelling)
            .filter(|seed| matches!(&seed.seed_kind, SeedKind::Named(kind) if kind == "알림씨"))
            .ok_or_else(|| error(row.event(), "E_STATE_SPEC_EVENT",
                "전이 사건에 유일한 원문 알림씨 선언이 필요합니다"))?;
        let payload_type = TypeRef::Named(event.canonical_name.clone());
        let guard_site = row.guard();
        let guard = unique_definition(program, &guard_site.spelling)
            .filter(|_| !shadowed(&guard_site.spelling))
            .filter(|seed| matches!(seed.seed_kind, SeedKind::Semssi | SeedKind::ValueFunc)
                && seed.result_type.as_ref() == Some(&TypeRef::Named("참거짓".into()))
                && accepts_payload(seed, &payload_type))
            .ok_or_else(|| error(guard_site, "E_STATE_SPEC_GUARD",
                "조건은 참거짓을 돌려주는 원문 함수여야 하며, 받는자리가 있으면 사건 알림씨 하나를 받아야 합니다"))?;
        let action = match row.action() {
            Action::None => BoundAction::None,
            Action::PlanSource(_) => BoundAction::QuotedPlan,
            Action::Named(site) => {
                let seed = unique_definition(program, &site.spelling)
                    .filter(|_| !shadowed(&site.spelling))
                    .filter(|seed| seed.seed_kind == SeedKind::Umjikssi && accepts_payload(seed, &payload_type))
                    .ok_or_else(|| error(site, "E_STATE_SPEC_ACTION",
                        "행동은 원문 움직씨여야 하며, 받는자리가 있으면 사건 알림씨 하나를 받아야 합니다"))?;
                BoundAction::Callable(seed.id)
            }
        };
        let (from, to) = row.states();
        transitions.push(BoundTransition {
            from, to, event: event.id, payload: (row.payload().spelling.clone(), payload_type),
            guard: guard.id, guard_span: guard_site.span, action,
        });
    }
    Ok(transitions)
}

impl BoundTransition {
    pub(crate) fn check_guard(
        &self, program: &CanonProgram, plan: &NumericConstraintPlan,
    ) -> Result<(), BindingError> {
        let guard = program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed)
            .find(|seed| seed.id == self.guard);
        guard.ok_or_else(|| "조건 원문 선언이 변경됐습니다".to_owned())
            .and_then(|guard| FunctionGraphs::closed_source_definitions(program, guard, plan))
            .map(|_| ())
            .map_err(|diagnostic| BindingError {
                span: self.guard_span,
                code: "E_STATE_SPEC_GUARD_EFFECT",
                message: format!("조건에는 바깥 값 갈무리와 효과가 없는 원문 함수만 허용됩니다. {diagnostic}"),
            })
    }

    // The first execution entry still requires a bound instance. Read back
    // the typed transition before that guard; an AST-only spec is insufficient.
    pub(crate) fn matches(
        &self, program: &CanonProgram, source: &ddonirang_lang::state_machine_spec::Transition<usize>,
    ) -> bool {
        let event = unique_definition(program, &source.event().spelling);
        let guard = unique_definition(program, &source.guard().spelling);
        let action_matches = match (&self.action, source.action()) {
            (BoundAction::None, Action::None) | (BoundAction::QuotedPlan, Action::PlanSource(_)) => true,
            (BoundAction::Callable(id), Action::Named(site)) =>
                unique_definition(program, &site.spelling).is_some_and(|seed| seed.id == *id),
            _ => false,
        };
        (self.from,self.to) == source.states()
            && event.is_some_and(|seed| seed.id == self.event
                && self.payload.1 == TypeRef::Named(seed.canonical_name.clone()))
            && self.payload.0 == source.payload().spelling
            && guard.is_some_and(|seed| seed.id == self.guard)
            && action_matches
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TransitionSelection<T> {
    NoTransition,
    Unique(T),
    Ambiguous,
}

/// Select from one eligible set. The caller evaluates guards against its
/// settled frame. Ambiguity does not short-circuit the remaining guards:
/// a later evaluation failure still aborts this selection.
pub(crate) fn select_transition<T, E>(
    eligible: impl IntoIterator<Item = T>,
    mut guard: impl FnMut(&T) -> Result<bool, E>,
) -> Result<TransitionSelection<T>, E> {
    let mut selection = TransitionSelection::NoTransition;
    for transition in eligible {
        if guard(&transition)? {
            selection = match selection {
                TransitionSelection::NoTransition => TransitionSelection::Unique(transition),
                TransitionSelection::Unique(_) | TransitionSelection::Ambiguous => TransitionSelection::Ambiguous,
            };
        }
    }
    Ok(selection)
}

#[cfg(test)]
mod rd535_tests {
    use super::*;

    #[test]
    fn rd535_no_candidate_and_all_false_return_no_transition() {
        assert_eq!(select_transition([], |_| -> Result<bool, ()> { unreachable!() }),
            Ok(TransitionSelection::<u8>::NoTransition));
        assert_eq!(select_transition([1, 2], |_| Ok::<_, ()>(false)),
            Ok(TransitionSelection::NoTransition));
    }

    #[test]
    fn rd535_unique_and_ambiguous_do_not_depend_on_order() {
        for order in [[1, 2, 3], [3, 2, 1]] {
            assert_eq!(select_transition(order, |id| Ok::<_, ()>(*id == 2)),
                Ok(TransitionSelection::Unique(2)));
            let mut visited = Vec::new();
            let selected = select_transition(order, |id| {
                visited.push(*id);
                Ok::<_, ()>(*id != 2)
            });
            assert_eq!(selected, Ok(TransitionSelection::Ambiguous));
            assert_eq!(visited, order);
        }
    }

    #[test]
    fn rd535_fault_after_two_true_guards_overrides_ambiguity() {
        let mut visited = Vec::new();
        let selected = select_transition([1, 2, 3], |id| {
            visited.push(*id);
            if *id == 3 { Err("guard fault") } else { Ok(true) }
        });
        assert_eq!(selected, Err("guard fault"));
        assert_eq!(visited, [1, 2, 3]);
    }
}
