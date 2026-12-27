use crate::ast::{Body, CanonProgram, Expr, ExprKind, Literal, SeedDef, SeedKind, Span, Stmt, TopLevelItem};

use super::{ParseError, Parser};

// A witness denotes a reachable path that has not assigned the result. This
// pass reports only paths witnessed through a closed sum match.
#[derive(Clone, Copy)]
enum MissingResult {
    Entry,
    SumArm(Span),
}

/// `에 따라`, `해보고 안되면` and `바탕으로` run their bodies as statements. A
/// `}한것` block that ends with one would hand over an empty value, so every
/// value has to come from a callable that sets its result instead.
pub(super) fn valueless_block_end(body: &Body) -> Option<ParseError> {
    match body.stmts.last()? {
        Stmt::SumMatch { arms, default_body, .. } => arms.iter().map(|arm| &arm.body)
            .chain(default_body)
            .find(|arm| !always_leaves(arm))
            .map(|arm| ParseError {
                span: arm.stmts.last().map_or(arm.span, Parser::stmt_span),
                message: "E_VALUE_BLOCK_END: `에 따라`로 끝나는 `{ … }한것`은 갈래의 끝 값을 내지 않습니다. 이 일을 셈씨로 빼고 갈래마다 `이름 <- 값.`으로 답을 담으세요".into(),
            }),
        end @ (Stmt::Try { .. } | Stmt::Contract { .. }) if !statement_leaves(end) => {
            let form = if matches!(end, Stmt::Try { .. }) { "해보고 안되면" } else { "바탕으로" };
            Some(ParseError {
                span: Parser::stmt_span(end),
                message: format!("E_VALUE_BLOCK_END: `{form}` 문장으로 끝나는 `{{ … }}한것`은 낼 값이 없습니다. 그 문장 뒤에 낼 값을 한 줄 적으세요 (예: `5.`)"),
            })
        }
        Stmt::If { then_body, else_body, .. } => valueless_block_end(then_body)
            .or_else(|| else_body.as_ref().and_then(valueless_block_end)),
        Stmt::Choose { branches, else_body, .. } => branches.iter().map(|branch| &branch.body)
            .chain([else_body]).find_map(valueless_block_end),
        Stmt::RequiredBlock { body, .. } => valueless_block_end(body),
        _ => None,
    }
}

fn always_leaves(body: &Body) -> bool {
    body.stmts.iter().any(statement_leaves)
}

fn statement_leaves(statement: &Stmt) -> bool {
    match statement {
        Stmt::Return { .. } | Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => true,
        Stmt::If { then_body, else_body: Some(other), .. } => always_leaves(then_body) && always_leaves(other),
        Stmt::Choose { branches, else_body, .. } => branches.iter().all(|branch| always_leaves(&branch.body))
            && always_leaves(else_body),
        Stmt::SumMatch { arms, default_body, .. } => arms.iter().map(|arm| &arm.body)
            .chain(default_body).all(always_leaves),
        Stmt::Contract { then_body: Some(then_body), else_body, .. } => always_leaves(then_body) && always_leaves(else_body),
        Stmt::RequiredBlock { body, .. } => always_leaves(body),
        _ => false,
    }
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
        authored_item_count: usize,
    ) -> Result<(), ParseError> {
        let mut writes_to_result: HashSet<_> = names.uses().iter().filter_map(|site| {
            let BindingState::Final(key) = *site.state() else { return None };
            let definition = names.definition(key)?;
            (definition.kind() == DefinitionKind::ResultPlace).then_some(site.node())
        }).collect();
        // ForEach intentionally keeps its lexical facts opaque to ordinary
        // name resolution. Use the parser's checked assignment-site owner.
        writes_to_result.extend(self.result_place_writes.iter().copied());
        let boolean_constants = names.uses().iter().filter_map(|site| {
            if !matches!(site.state(), BindingState::Unresolved(crate::name_resolution::Issue::UnknownName)) {
                return None;
            }
            match site.spelling() {
                "참" => Some((site.node(), true)),
                "거짓" => Some((site.node(), false)),
                _ => None,
            }
        }).collect();
        let check = ResultTerminalCheck { writes_to_result, boolean_constants };
        for TopLevelItem::SeedDef(seed) in program.items.iter().take(authored_item_count) {
            if seed.result_type.is_some() {
                if let Some(body) = &seed.body {
                    let exits = check.body(body, false)?;
                    if seed.seed_kind == SeedKind::Semssi && seed.proof_header.is_none() {
                        if exits.next == Some(false) {
                            let (span, reason) = if let Some(span) = exits.loop_gap {
                                let end = program.origin.source.get(span.start..span.end)
                                    .map_or(span.end, |header| span.start + header.trim_end().len());
                                (Span::new(span.start, end), "반복이 0회면")
                            } else {
                                (exits.missing_span.unwrap_or(body.span), "이 경로는")
                            };
                            return Err(ParseError {
                                span,
                                message: format!(
                                    "E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED: {reason} '{}' 결과 자리를 채우지 않고 정상 종료할 수 있습니다",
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
    loop_gap: Option<Span>,
    missing_span: Option<Span>,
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
            loop_gap: self.loop_gap.or(other.loop_gap),
            missing_span: self.missing_span.or(other.missing_span),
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
    boolean_constants: std::collections::HashMap<crate::ast::NodeId, bool>,
}

impl ResultTerminalCheck {
    fn constant_condition(&self, expression: &Expr) -> Option<bool> {
        match &expression.kind {
            ExprKind::Literal(Literal::Bool(value)) => Some(*value),
            ExprKind::Var(_) => self.boolean_constants.get(&expression.id).copied(),
            ExprKind::Eval { thunk, mode: crate::ast::ThunkEvalMode::Bool } => {
                let ExprKind::Thunk(body) = &thunk.kind else { return None };
                let [Stmt::Expr { expr, .. }] = body.stmts.as_slice() else { return None };
                self.constant_condition(expr)
            },
            _ => None,
        }
    }

    fn body(&self, body: &Body, assigned: bool) -> Result<ResultExits, ParseError> {
        let mut exits = ResultExits::continuing(assigned);
        for statement in &body.stmts {
            let Some(on_entry) = exits.next else { break };
            let next = self.statement(statement, on_entry)?;
            exits.next = next.next;
            exits.break_loop = meet_assignment(exits.break_loop, next.break_loop);
            exits.wrote_result |= next.wrote_result;
            if exits.next == Some(false) {
                exits.loop_gap = exits.loop_gap.or(next.loop_gap);
                exits.missing_span = next.missing_span.or(exits.missing_span);
            } else {
                exits.loop_gap = None;
                exits.missing_span = None;
            }
        }
        if exits.next == Some(false) && exits.missing_span.is_none() {
            exits.missing_span = Some(body.span);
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
            Stmt::If { span, condition, then_body, else_body, .. } => {
                let mut exits = match self.constant_condition(condition) {
                    Some(true) => self.body(then_body, assigned)?,
                    Some(false) => self.optional_body(else_body.as_ref(), assigned)?,
                    _ => self.body(then_body, assigned)?
                        .alternatives(self.optional_body(else_body.as_ref(), assigned)?),
                };
                if exits.next == Some(false) && exits.missing_span.is_none() {
                    exits.missing_span = Some(*span);
                }
                exits
            },
            Stmt::Choose { branches, else_body, .. } => {
                let mut exits = ResultExits::default();
                for branch in branches {
                    if self.constant_condition(&branch.condition) == Some(false) {
                        continue;
                    }
                    exits = exits.alternatives(self.body(&branch.body, assigned)?);
                    if self.constant_condition(&branch.condition) == Some(true) {
                        return Ok(exits);
                    }
                }
                exits.alternatives(self.body(else_body, assigned)?)
            }
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                if let ExprKind::SumBranchValue { owner, branch, .. } = &subject.kind {
                    if let Some(arm) = arms.iter().find(|arm| arm.owner == *owner && arm.branch == *branch) {
                        self.body(&arm.body, assigned)?
                    } else if let Some(body) = default_body {
                        self.body(body, assigned)?
                    } else {
                        ResultExits::default()
                    }
                } else {
                    let mut exits = ResultExits::default();
                    for arm in arms {
                        exits = exits.alternatives(self.body(&arm.body, assigned)?);
                    }
                    if let Some(body) = default_body {
                        exits = exits.alternatives(self.body(body, assigned)?);
                    }
                    exits
                }
            }
            Stmt::Repeat { body, .. } => {
                let body = self.body(body, assigned)?;
                ResultExits { next: body.break_loop, wrote_result: body.wrote_result,
                    ..ResultExits::default() }
            }
            Stmt::While { span, condition, body, .. } => {
                // Only a literal true condition rules out the zero-entry edge.
                // A nonempty iteration is not proved from call-site values.
                if (self.constant_condition(condition) == Some(false)) {
                    ResultExits { loop_gap: (!assigned).then(|| Span::new(span.start, body.span.start)),
                        ..ResultExits::continuing(assigned) }
                } else {
                    let body_exits = self.body(body, assigned)?;
                    let always_enters = (self.constant_condition(condition) == Some(true));
                    let next = if always_enters { body_exits.break_loop }
                        else { meet_assignment(Some(assigned), body_exits.break_loop) };
                    let loop_gap = (!always_enters && !assigned && body_exits.wrote_result)
                        .then(|| Span::new(span.start, body.span.start));
                    ResultExits { next, wrote_result: body_exits.wrote_result, loop_gap, ..ResultExits::default() }
                }
            }
            Stmt::ForEach { span, body, .. } => {
                let body_exits = self.body(body, assigned)?;
                // Even when this call supplies a nonempty collection, the
                // callable's result cannot depend on entering the repetition.
                let loop_gap = (!assigned && body_exits.wrote_result)
                    .then(|| Span::new(span.start, body.span.start));
                ResultExits { wrote_result: body_exits.wrote_result, loop_gap,
                    ..ResultExits::continuing(assigned) }
            }
            Stmt::Try { mode: crate::ast::TryMode::Recovery { .. }, body, .. } =>
                ResultExits::continuing(assigned).alternatives(self.body(body, assigned)?),
            Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::Try { body, .. } => self.body(body, assigned)?,
            Stmt::Contract { kind, mode, condition, then_body, else_body, .. } => {
                use crate::ast::{ContractKind, ContractMode};
                let literal = self.constant_condition(condition);
                let mut exits = ResultExits::default();
                if literal != Some(false) {
                    exits = self.optional_body(then_body.as_ref(), assigned)?;
                }
                if literal != Some(true) {
                    let mut failure = self.body(else_body, assigned)?;
                    if let Some(on_entry) = failure.next {
                        let mut continuation = ResultExits::default();
                        if *mode == ContractMode::Alert {
                            continuation = ResultExits::continuing(on_entry);
                        }
                        // A failed postcondition can recover and then run its
                        // success body. A failed precondition cannot do that.
                        if *kind == ContractKind::Post && literal != Some(false) {
                            continuation = continuation.alternatives(
                                self.optional_body(then_body.as_ref(), on_entry)?,
                            );
                        }
                        failure.next = continuation.next;
                        failure.break_loop = meet_assignment(failure.break_loop, continuation.break_loop);
                        failure.wrote_result |= continuation.wrote_result;
                        if failure.next == Some(false) {
                            failure.loop_gap = failure.loop_gap.or(continuation.loop_gap);
                            failure.missing_span = continuation.missing_span.or(failure.missing_span);
                        } else {
                            failure.loop_gap = None;
                            failure.missing_span = None;
                        }
                    }
                    exits = exits.alternatives(failure);
                }
                exits
            },
            Stmt::Hook { body, .. } | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. }
            | Stmt::LifecycleBlock { body, .. } =>
                ResultExits::continuing(assigned).alternatives(self.body(body, assigned)?),
            Stmt::Guard { condition, body, .. } => {
                if (self.constant_condition(condition) == Some(false)) {
                    ResultExits::continuing(assigned)
                } else {
                    let body = self.body(body, assigned)?;
                    // The guard-rejected execution cannot publish a callable result.
                    let next = (!(self.constant_condition(condition) == Some(true)))
                        .then_some(assigned);
                    ResultExits { wrote_result: body.wrote_result, next, ..ResultExits::default() }
                }
            }
            _ => ResultExits::continuing(assigned),
        };
        Ok(exits)
    }
}

#[cfg(test)]
mod tests {
    use crate::{parse_v25_with_mode, parser::ParseMode};

    fn check(body: &str) -> Result<(), String> {
        let source = format!("(물:바른수) 보낼몫:바른수:셈씨 := {{ {body} }}.");
        parse_v25_with_mode(&source, "result.ddn", ParseMode::Strict)
            .map(|_| ())
            .map_err(|error| error.message.to_string())
    }

    #[test]
    fn ordinary_callable_requires_result_on_every_normal_exit() {
        for body in [
            "(물 >= 5)이면 { 3 -> 보낼몫. }.",
            "(물 >= 5)이면 { 3 -> 보낼몫. } 아니면 { 1 -> 기록값. }.",
            "{ 물 < 0 }인 동안 { 1 -> 보낼몫. 멈추기. }.",
            "{ 거짓 }인 동안 { 1 -> 보낼몫. }.",
            "(집수) 차림[1,2]에 대해 { 집수 -> 보낼몫. }.",
            "1 -> 기록값.",
        ] {
            let error = check(body).unwrap_err();
            assert!(error.contains("E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED"), "{body}: {error}");
        }
    }

    #[test]
    fn value_block_must_not_end_with_a_choice_that_yields_nothing() {
        let parse = |body: &str| parse_v25_with_mode(
            &format!("답씨:고름씨 := {{ $있음(값:바른수). $없음2. }}. 갑 := 답씨.$있음(값=5). ({{ {body} }}한것) 보여주기."),
            "value.ddn", ParseMode::Strict).map(|_| ()).map_err(|error| error.message.to_string());
        let choice = |first: &str, second: &str| format!(
            "갑에 따라 {{ 답씨.$있음(값)이면 {{ {first} }}. 답씨.$없음2이면 {{ {second} }}. }}.");
        for refused in [
            choice("값.", "0."),
            choice("값 보여주기.", "0."),
            choice("(값 > 3)이면 { 값. }.", "0."),
            format!("(참)이면 {{ {} }} 아니면 {{ 1. }}.", choice("값.", "0.")),
        ] {
            let error = parse(&refused).unwrap_err();
            assert!(error.contains("E_VALUE_BLOCK_END"), "{refused}: {error}");
        }
        for kept in [
            format!("{} 9.", choice("값 보여주기.", "0 보여주기.")),
            "(참)이면 { 5. } 아니면 { 6. }.".to_owned(),
        ] {
            assert!(parse(&kept).is_ok(), "{kept}: {:?}", parse(&kept));
        }
        // A mistake inside an arm keeps its own words instead of a claim that
        // the names of the arm were bound before.
        for (source, words) in [
            (choice("값 돌려줘.", "0."), "E_V25_RETURN_REMOVED"),
            (choice("(값 + ) 보여주기.", "0."), "표현식"),
        ] {
            let error = parse(&source).unwrap_err();
            assert!(error.contains(words), "{source}: {error}");
        }
    }

    #[test]
    fn loop_control_needs_a_loop_body_of_its_own() {
        let parse = |source: &str| parse_v25_with_mode(source, "loop.ddn", ParseMode::Strict)
            .map(|_| ()).map_err(|error| error.message.to_string());
        for word in ["멈추기", "건너뛰기"] {
            for outside in [
                format!("{word}."),
                format!("(참)이면 {{ {word}. }}."),
                format!("(매마디)마다 {{ {word}. }}."),
                format!("일:움직씨 := {{ {word}. }}."),
                format!("(하나) 차림[1]에 대해 {{ ({{ {word}. 1. }}한것) 보여주기. }}."),
            ] {
                let error = parse(&outside).unwrap_err();
                assert!(error.contains("E_LOOP_CONTROL_SCOPE"), "{outside}: {error}");
            }
            for inside in [
                format!("(하나) 차림[1]에 대해 {{ {word}. }}."),
                format!("{{ 거짓 }}인 동안 {{ (참)이면 {{ {word}. }}. }}."),
                format!("일:움직씨 := {{ 되풀이: {{ {word}. }}. }}."),
            ] {
                assert!(parse(&inside).is_ok(), "{inside}: {:?}", parse(&inside));
            }
        }
    }

    #[test]
    fn normal_exit_joins_preserve_result_and_skip_unreachable_paths() {
        for body in [
            "(물 >= 5)이면 { 3 -> 보낼몫. } 아니면 { 0 -> 보낼몫. }.",
            "0 -> 보낼몫. (물 >= 5)이면 { 3 -> 보낼몫. }.",
            "(물 >= 5)이면 { 3 -> 보낼몫. }. 0 -> 보낼몫.",
            "(참)이면 { 3 -> 보낼몫. } 아니면 { 마침. }.",
            "{ 거짓 }인 동안 { 마침. }. 2 -> 보낼몫.",
            "{ 참 }인 동안 { 1 -> 보낼몫. 멈추기. }.",
            "0 -> 보낼몫. 마침. 3 -> 보낼몫.",
        ] {
            assert!(check(body).is_ok(), "{body}: {:?}", check(body));
        }
        assert!(check("(물 >= 5)이면 { 마침. }. 0 -> 보낼몫.")
            .unwrap_err().contains("E_RESULTPLACE_TERMINAL_UNASSIGNED"));
    }
}
