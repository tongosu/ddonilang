use crate::ast::{Body, CanonProgram, Expr, ExprKind, Literal, SeedDef, SeedKind, Span, Stmt, TopLevelItem};

use super::{ParseError, Parser};

// A witness denotes a reachable path that has not assigned the result. This
// pass reports only paths witnessed through a closed sum match.
#[derive(Clone, Copy)]
enum MissingResult {
    Entry,
    SumArm(Span),
}

impl Parser {
    pub(super) fn validate_closed_sum_results(
        &self,
        program: &CanonProgram,
    ) -> Result<(), ParseError> {
        for TopLevelItem::SeedDef(seed) in &program.items {
            if seed.seed_kind != SeedKind::Semssi || seed.result_type.is_none() || seed.proof_header.is_some() {
                continue;
            }
            let Some(body) = &seed.body else { continue };
            let checker = ClosedSumResultCheck { seed };
            if let Some(MissingResult::SumArm(span)) = checker.body(body, MissingResult::Entry) {
                return Err(ParseError {
                    span,
                    message: format!(
                        "E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED: 이 갈래는 '{}' 결과 자리를 채우지 않고 정상 종료할 수 있습니다",
                        seed.canonical_name
                    ),
                });
            }
        }
        Ok(())
    }
}

struct ClosedSumResultCheck<'a> {
    seed: &'a SeedDef,
}

impl ClosedSumResultCheck<'_> {
    fn owns_target(&self, target: &Expr) -> bool {
        matches!(&target.kind, ExprKind::Var(name) if name == &self.seed.canonical_name)
    }

    // The parser rejects capture by arm binders. Stop the proof at explicit
    // declarations that could shadow the result place or a dispatch parameter.
    fn shadows_owner_scope(&self, name: &str) -> bool {
        name == self.seed.canonical_name || self.seed.params.iter().any(|pin| pin.pin_name == name)
    }

    fn body(&self, body: &Body, incoming: MissingResult) -> Option<MissingResult> {
        let mut missing = incoming;
        for statement in &body.stmts {
            missing = self.statement(statement, missing)?;
        }
        Some(missing)
    }

    fn statement(&self, statement: &Stmt, incoming: MissingResult) -> Option<MissingResult> {
        match statement {
            Stmt::Mutate { target, deferred: false, keep_on_failure: None, .. }
            | Stmt::ResultFlow { destination: target, .. } if self.owns_target(target) => None,
            Stmt::Return { .. } | Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => None,
            Stmt::SumMatch { subject, arms, default_body: None, .. } => {
                let visit = |arm: &crate::ast::SumMatchArm| {
                    self.body(&arm.body, MissingResult::SumArm(arm.span))
                };
                match &subject.kind {
                    ExprKind::SumBranchValue { owner, branch, .. } => arms.iter()
                        .find(|arm| arm.owner == *owner && arm.branch == *branch)
                        .and_then(visit),
                    ExprKind::Var(name)
                        if self.seed.params.iter().any(|pin| &pin.pin_name == name) =>
                    {
                        arms.iter().find_map(visit)
                    }
                    _ => None,
                }
            }
            Stmt::If { condition, then_body, else_body, .. } => {
                let otherwise = || else_body.as_ref().map_or(Some(incoming), |body| {
                    self.body(body, incoming)
                });
                match &condition.kind {
                    ExprKind::Literal(Literal::Bool(true)) => self.body(then_body, incoming),
                    ExprKind::Literal(Literal::Bool(false)) => otherwise(),
                    _ => match (self.body(then_body, incoming), otherwise()) {
                        (left @ Some(MissingResult::SumArm(_)), _) => left,
                        (_, right @ Some(MissingResult::SumArm(_))) => right,
                        (left, right) => left.or(right),
                    },
                }
            }
            Stmt::Definition { name, .. } | Stmt::DerivedBinding { name, .. }
                if self.shadows_owner_scope(name) => None,
            Stmt::DeclBlock { items, .. } if items.iter().any(|item| self.shadows_owner_scope(&item.name)) => None,
            // The body of a repetition supplies no definite first assignment.
            Stmt::ForEach { .. }
            | Stmt::Definition { .. } | Stmt::DerivedBinding { .. } | Stmt::DeclBlock { .. }
            | Stmt::SumDefinition { .. } | Stmt::Mutate { .. } | Stmt::ResultFlow { .. }
            | Stmt::Expr { .. } | Stmt::Show { .. } | Stmt::Inspect { .. }
            | Stmt::PublicObservation { .. } | Stmt::MetaBlock { .. } | Stmt::Pragma { .. } => Some(incoming),
            // These constructs require their own control-flow rules. A path
            // through one of them is outside this closed-sum proof.
            _ => None,
        }
    }
}


use crate::name_resolution::{BindingState, DefinitionKind, NameResolutionFacts};
use std::collections::HashSet;

impl Parser {
    pub(super) fn validate_result_terminals(
        &self,
        program: &CanonProgram,
        names: &NameResolutionFacts,
    ) -> Result<(), ParseError> {
        let mut writes_to_result: HashSet<_> = names.uses().iter().filter_map(|site| {
            let BindingState::Final(key) = *site.state() else { return None };
            let definition = names.definition(key)?;
            (definition.kind() == DefinitionKind::ResultPlace).then_some(site.node())
        }).collect();
        // ForEach intentionally keeps its lexical facts opaque to ordinary
        // name resolution. Use the parser's checked assignment-site owner.
        writes_to_result.extend(self.result_place_writes.iter().copied());
        let check = ResultTerminalCheck { writes_to_result };
        for TopLevelItem::SeedDef(seed) in &program.items {
            if seed.result_type.is_some() {
                if let Some(body) = &seed.body {
                    let exits = check.body(body, false)?;
                    if seed.seed_kind == SeedKind::Semssi && seed.proof_header.is_none() {
                        if let Some(span) = exits.for_each_gap.filter(|_| exits.next == Some(false)) {
                            let end = program.origin.source.get(span.start..span.end)
                                .map_or(span.end, |header| span.start + header.trim_end().len());
                            return Err(ParseError {
                                span: Span::new(span.start, end),
                                message: format!(
                                    "E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED: 반복이 0회면 '{}' 결과 자리를 채우지 않고 정상 종료할 수 있습니다",
                                    seed.canonical_name
                                ),
                            });
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct ResultExits {
    next: Option<bool>,
    break_loop: Option<bool>,
    wrote_result: bool,
    for_each_gap: Option<Span>,
}

impl ResultExits {
    fn continuing(assigned: bool) -> Self {
        Self { next: Some(assigned), ..Self::default() }
    }

    fn alternatives(self, other: Self) -> Self {
        Self {
            next: meet_assignment(self.next, other.next),
            break_loop: meet_assignment(self.break_loop, other.break_loop),
            wrote_result: self.wrote_result || other.wrote_result,
            for_each_gap: self.for_each_gap.or(other.for_each_gap),
        }
    }
}

/// None is an unreachable edge. Every reachable edge must carry a result.
fn meet_assignment(left: Option<bool>, right: Option<bool>) -> Option<bool> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left && right),
        (left, right) => left.or(right),
    }
}

struct ResultTerminalCheck {
    writes_to_result: HashSet<crate::ast::NodeId>,
}

impl ResultTerminalCheck {
    fn body(&self, body: &Body, assigned: bool) -> Result<ResultExits, ParseError> {
        let mut exits = ResultExits::continuing(assigned);
        for statement in &body.stmts {
            let Some(on_entry) = exits.next else { break };
            let next = self.statement(statement, on_entry)?;
            exits.next = next.next;
            exits.break_loop = meet_assignment(exits.break_loop, next.break_loop);
            exits.wrote_result |= next.wrote_result;
            exits.for_each_gap = if exits.next == Some(false) {
                exits.for_each_gap.or(next.for_each_gap)
            } else { None };
        }
        Ok(exits)
    }

    fn optional_body(&self, body: Option<&Body>, assigned: bool) -> Result<ResultExits, ParseError> {
        body.map_or_else(|| Ok(ResultExits::continuing(assigned)), |body| self.body(body, assigned))
    }

    fn statement(&self, statement: &Stmt, assigned: bool) -> Result<ResultExits, ParseError> {
        let exits = match statement {
            Stmt::Finish { span, .. } if !assigned => return Err(ParseError {
                span: *span,
                message: "E_RESULTPLACE_TERMINAL_UNASSIGNED: 마침에 도달하기 전에 현재 결과 자리를 채워야 합니다".into(),
            }),
            Stmt::Finish { .. } | Stmt::Return { .. } | Stmt::ContinueLoop { .. } => ResultExits::default(),
            Stmt::Break { .. } => ResultExits { break_loop: Some(assigned), ..ResultExits::default() },
            Stmt::Mutate { target, deferred: false, keep_on_failure: None, .. }
            | Stmt::ResultFlow { destination: target, .. } if self.writes_to_result.contains(&target.id) =>
                ResultExits { wrote_result: true, ..ResultExits::continuing(true) },
            Stmt::If { condition, then_body, else_body, .. } => match &condition.kind {
                ExprKind::Literal(Literal::Bool(true)) => self.body(then_body, assigned)?,
                ExprKind::Literal(Literal::Bool(false)) => self.optional_body(else_body.as_ref(), assigned)?,
                _ => self.body(then_body, assigned)?
                    .alternatives(self.optional_body(else_body.as_ref(), assigned)?),
            },
            Stmt::Choose { branches, else_body, .. } => {
                let mut exits = self.body(else_body, assigned)?;
                for branch in branches {
                    exits = exits.alternatives(self.body(&branch.body, assigned)?);
                }
                exits
            }
            Stmt::SumMatch { arms, default_body, .. } => {
                let mut exits = ResultExits::default();
                for arm in arms {
                    exits = exits.alternatives(self.body(&arm.body, assigned)?);
                }
                if let Some(body) = default_body {
                    exits = exits.alternatives(self.body(body, assigned)?);
                }
                exits
            }
            Stmt::Repeat { body, .. } => {
                let body = self.body(body, assigned)?;
                ResultExits { next: body.break_loop, wrote_result: body.wrote_result,
                    ..ResultExits::default() }
            }
            Stmt::While { body, .. } => {
                let body = self.body(body, assigned)?;
                ResultExits { wrote_result: body.wrote_result, ..ResultExits::continuing(assigned) }
            }
            Stmt::ForEach { span, body, .. } => {
                let body_exits = self.body(body, assigned)?;
                // Even when this call supplies a nonempty collection, the
                // callable's result cannot depend on entering the repetition.
                let for_each_gap = (!assigned && body_exits.wrote_result)
                    .then(|| Span::new(span.start, body.span.start));
                ResultExits { wrote_result: body_exits.wrote_result, for_each_gap,
                    ..ResultExits::continuing(assigned) }
            }
            Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::Try { body, .. } => self.body(body, assigned)?,
            Stmt::Contract { then_body, else_body, .. } =>
                self.optional_body(then_body.as_ref(), assigned)?.alternatives(self.body(else_body, assigned)?),
            Stmt::Hook { body, .. } | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. }
            | Stmt::LifecycleBlock { body, .. } =>
                ResultExits::continuing(assigned).alternatives(self.body(body, assigned)?),
            Stmt::Guard { body, .. } => {
                let body = self.body(body, assigned)?;
                ResultExits { wrote_result: body.wrote_result, ..ResultExits::continuing(assigned) }
            }
            _ => ResultExits::continuing(assigned),
        };
        Ok(exits)
    }
}
