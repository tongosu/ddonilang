//! Existing effect checks and structured literal parsing; original method bodies and Parser ownership retained.
use super::*;

impl Parser {
    pub(super) fn validate_eval_body(
        &self,
        body: &Body,
        mode: ThunkEvalMode,
        span: Span,
    ) -> Result<(), ParseError> {
        let label = match mode {
            ThunkEvalMode::Value => "}한것",
            ThunkEvalMode::Bool => "}인것",
            ThunkEvalMode::Not => "}아닌것",
            ThunkEvalMode::Do => "}하고",
            ThunkEvalMode::Pipe => "}해서",
        };
        if matches!(mode, ThunkEvalMode::Bool | ThunkEvalMode::Not) {
            // Only the last sentence gives the truth value. A sentence before it
            // that only computes a value would be dropped without a word. A display
            // still shows its value, so it may come first.
            if self.source_epoch == SourceEpoch::V25
                && body.stmts.split_last().is_some_and(|(_, earlier)| earlier.iter().any(|stmt| matches!(stmt,
                    Stmt::Expr { .. } | Stmt::PublicObservation { .. })))
            {
                return Err(ParseError {
                    span,
                    message: "E_CONDITION_SINGLE: 조건에는 참거짓을 내는 식을 하나만 적습니다. 둘 다 살피려면 `그리고`로 이어 주세요".to_string(),
                });
            }
            if self.body_has_mutation(body) {
                return Err(ParseError {
                    span,
                    message: format!("Gate0: {} 안에서는 '<-'를 사용할 수 없습니다", label),
                });
            }
            if self.body_has_eval_do(body) {
                return Err(ParseError {
                    span,
                    message: format!("Gate0: {} 안에서는 '}}하고'를 사용할 수 없습니다", label),
                });
            }
            if self.body_has_random(body) {
                // `(조건)`: the parenthesis spelling has no `}인것` to name.
                if self.source.get(span.start..).is_some_and(|rest| rest.starts_with('(')) {
                    return Err(ParseError {
                        span,
                        message: "E_CONDITION_RANDOM: 조건에서는 난수를 뽑을 수 없습니다. 조건은 살피기만 합니다. 뽑은 값을 먼저 이름에 담고 그 이름을 조건에 적으세요. 예: `값 := (1, 6) 무작위정수. (값 > 3)이면 { … }.`".into(),
                    });
                }
                return Err(ParseError {
                    span,
                    message: format!("Gate0: {} 안에서는 무작위 함수를 사용할 수 없습니다", label),
                });
            }
        }
        if matches!(mode, ThunkEvalMode::Value | ThunkEvalMode::Pipe)
            && self.body_has_mutation(body)
        {
            return Err(ParseError {
                span,
                message: format!("Gate0: {} 안에서는 '<-'를 사용할 수 없습니다", label),
            });
        }
        Ok(())
    }

    pub(super) fn validate_guard_body(&self, body: &Body, span: Span) -> Result<(), ParseError> {
        if self.body_has_mutation(body) {
            return Err(ParseError {
                span,
                message: "Gate0: 늘지켜보고 안에서는 '<-'를 사용할 수 없습니다".to_string(),
            });
        }
        if self.body_has_eval_do(body) {
            return Err(ParseError {
                span,
                message: "Gate0: 늘지켜보고 안에서는 '}하고'를 사용할 수 없습니다".to_string(),
            });
        }
        if self.body_has_random(body) {
            return Err(ParseError {
                span,
                message: "Gate0: 늘지켜보고 안에서는 무작위 함수를 사용할 수 없습니다".to_string(),
            });
        }
        for stmt in &body.stmts {
            match stmt {
                Stmt::Expr { expr, .. } => {
                    if !matches!(expr.kind, ExprKind::Call { .. }) {
                        return Err(ParseError {
                            span: expr.span,
                            message: "Gate0: 늘지켜보고 안에서는 호출식만 허용합니다".to_string(),
                        });
                    }
                }
                _ => {
                    return Err(ParseError {
                        span,
                        message: "Gate0: 늘지켜보고 안에서는 호출식만 허용합니다".to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    pub(super) fn validate_quantifier_body(&self, body: &Body, span: Span) -> Result<(), ParseError> {
        if self.body_has_mutation(body) {
            return Err(ParseError {
                span,
                message: "AGE4: 양화 블록 안에서는 '<-'를 사용할 수 없습니다".to_string(),
            });
        }
        if self.body_has_show(body) {
            return Err(ParseError {
                span,
                message: "AGE4: 양화 블록 안에서는 '보여주기'를 사용할 수 없습니다".to_string(),
            });
        }
        Ok(())
    }

    pub(super) fn body_has_mutation(&self, body: &Body) -> bool {
        body.stmts.iter().any(|stmt| self.stmt_has_mutation(stmt))
    }

    pub(super) fn body_has_eval_do(&self, body: &Body) -> bool {
        body.stmts.iter().any(|stmt| self.stmt_has_eval_do(stmt))
    }

    pub(super) fn body_has_random(&self, body: &Body) -> bool {
        body.stmts.iter().any(|stmt| self.stmt_has_random(stmt))
    }

    pub(super) fn body_has_show(&self, body: &Body) -> bool {
        body.stmts.iter().any(|stmt| self.stmt_has_show(stmt))
    }

    pub(super) fn stmt_has_mutation(&self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::SumDefinition { .. } => false,
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                self.expr_has_mutation(subject)
                    || arms.iter().any(|arm| self.body_has_mutation(&arm.body))
                    || default_body.as_ref().map_or(false, |body| self.body_has_mutation(body))
            }
            Stmt::DeclBlock { items, .. } => items.iter().any(|item| {
                item.value
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_mutation(expr))
            }),
            Stmt::Definition { value, .. } => self.expr_has_mutation(value),
            Stmt::Mutate { .. } | Stmt::ResultFlow { .. } | Stmt::DerivedBinding {..} => true,
            Stmt::Expr { expr, .. } => self.expr_has_mutation(expr),
            Stmt::Receive {
                condition, body, ..
            } => {
                condition
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_mutation(expr))
                    || self.body_has_mutation(body)
            }
            Stmt::Send {
                sender,
                payload,
                receiver,
                ..
            } => {
                sender
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_mutation(expr))
                    || self.expr_has_mutation(payload)
                    || self.expr_has_mutation(receiver)
            }
            Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => self.expr_has_mutation(expr),
            Stmt::Return { value, .. } => self.expr_has_mutation(value),
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.expr_has_mutation(condition)
                    || self.body_has_mutation(then_body)
                    || else_body
                        .as_ref()
                        .map_or(false, |body| self.body_has_mutation(body))
            }
            Stmt::Try { action, body, .. } => {
                self.expr_has_mutation(action) || self.body_has_mutation(body)
            }
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => {
                branches.iter().any(|branch| {
                    self.expr_has_mutation(&branch.condition)
                        || self.body_has_mutation(&branch.body)
                }) || self.body_has_mutation(else_body)
            }
            Stmt::Repeat { body, .. } => self.body_has_mutation(body),
            Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => self.body_has_mutation(body),
            Stmt::Hook { body, .. } => self.body_has_mutation(body),
            Stmt::HookWhenBecomes {
                condition, body, ..
            }
            | Stmt::HookWhile {
                condition, body, ..
            } => self.expr_has_mutation(condition) || self.body_has_mutation(body),
            Stmt::While {
                condition, body, ..
            } => self.expr_has_mutation(condition) || self.body_has_mutation(body),
            Stmt::ForEach { iterable, body, .. } => {
                self.expr_has_mutation(iterable) || self.body_has_mutation(body)
            }
            Stmt::Quantifier { body, .. } => self.body_has_mutation(body),
            Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => false,
            Stmt::Contract {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.expr_has_mutation(condition)
                    || self.body_has_mutation(else_body)
                    || then_body
                        .as_ref()
                        .map_or(false, |body| self.body_has_mutation(body))
            }
            Stmt::Guard {
                condition, body, ..
            } => self.expr_has_mutation(condition) || self.body_has_mutation(body),
            Stmt::MetaBlock { .. } => false,
            Stmt::PublicObservation { fields, .. } => fields
                .iter()
                .any(|field| self.expr_has_mutation(&field.value)),
            Stmt::Pragma { .. } => false,
        }
    }

    pub(super) fn stmt_has_eval_do(&self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::SumDefinition { .. } => false,
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                self.expr_has_eval_do(subject)
                    || arms.iter().any(|arm| self.body_has_eval_do(&arm.body))
                    || default_body.as_ref().map_or(false, |body| self.body_has_eval_do(body))
            }
            Stmt::DeclBlock { items, .. } => items.iter().any(|item| {
                item.value
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_eval_do(expr))
            }),
            Stmt::Definition { value, .. } | Stmt::DerivedBinding {value,..} => self.expr_has_eval_do(value),
            Stmt::ResultFlow {
                producer,
                destination,
                ..
            } => self.expr_has_eval_do(producer) || self.expr_has_eval_do(destination),
            Stmt::Expr { expr, .. } => self.expr_has_eval_do(expr),
            Stmt::Receive {
                condition, body, ..
            } => {
                condition
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_eval_do(expr))
                    || self.body_has_eval_do(body)
            }
            Stmt::Send {
                sender,
                payload,
                receiver,
                ..
            } => {
                sender
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_eval_do(expr))
                    || self.expr_has_eval_do(payload)
                    || self.expr_has_eval_do(receiver)
            }
            Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => self.expr_has_eval_do(expr),
            Stmt::Return { value, .. } => self.expr_has_eval_do(value),
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.expr_has_eval_do(condition)
                    || self.body_has_eval_do(then_body)
                    || else_body
                        .as_ref()
                        .map_or(false, |body| self.body_has_eval_do(body))
            }
            Stmt::Try { action, body, .. } => {
                self.expr_has_eval_do(action) || self.body_has_eval_do(body)
            }
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => {
                branches.iter().any(|branch| {
                    self.expr_has_eval_do(&branch.condition) || self.body_has_eval_do(&branch.body)
                }) || self.body_has_eval_do(else_body)
            }
            Stmt::Repeat { body, .. } => self.body_has_eval_do(body),
            Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => self.body_has_eval_do(body),
            Stmt::Hook { body, .. } => self.body_has_eval_do(body),
            Stmt::HookWhenBecomes {
                condition, body, ..
            }
            | Stmt::HookWhile {
                condition, body, ..
            } => self.expr_has_eval_do(condition) || self.body_has_eval_do(body),
            Stmt::While {
                condition, body, ..
            } => self.expr_has_eval_do(condition) || self.body_has_eval_do(body),
            Stmt::ForEach { iterable, body, .. } => {
                self.expr_has_eval_do(iterable) || self.body_has_eval_do(body)
            }
            Stmt::Quantifier { body, .. } => self.body_has_eval_do(body),
            Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => false,
            Stmt::Contract {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.expr_has_eval_do(condition)
                    || self.body_has_eval_do(else_body)
                    || then_body
                        .as_ref()
                        .map_or(false, |body| self.body_has_eval_do(body))
            }
            Stmt::Guard {
                condition, body, ..
            } => self.expr_has_eval_do(condition) || self.body_has_eval_do(body),
            Stmt::Mutate { .. } => false,
            Stmt::MetaBlock { .. } => false,
            Stmt::PublicObservation { fields, .. } => fields
                .iter()
                .any(|field| self.expr_has_eval_do(&field.value)),
            Stmt::Pragma { .. } => false,
        }
    }

    pub(super) fn stmt_has_random(&self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::SumDefinition { .. } => false,
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                self.expr_has_random(subject)
                    || arms.iter().any(|arm| self.body_has_random(&arm.body))
                    || default_body.as_ref().map_or(false, |body| self.body_has_random(body))
            }
            Stmt::DeclBlock { items, .. } => items.iter().any(|item| {
                item.value
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_random(expr))
            }),
            Stmt::Definition { value, .. } | Stmt::DerivedBinding {value,..} => self.expr_has_random(value),
            Stmt::ResultFlow {
                producer,
                destination,
                ..
            } => self.expr_has_random(producer) || self.expr_has_random(destination),
            Stmt::Expr { expr, .. } => self.expr_has_random(expr),
            Stmt::Receive {
                condition, body, ..
            } => {
                condition
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_random(expr))
                    || self.body_has_random(body)
            }
            Stmt::Send {
                sender,
                payload,
                receiver,
                ..
            } => {
                sender
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_random(expr))
                    || self.expr_has_random(payload)
                    || self.expr_has_random(receiver)
            }
            Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => self.expr_has_random(expr),
            Stmt::Return { value, .. } => self.expr_has_random(value),
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.expr_has_random(condition)
                    || self.body_has_random(then_body)
                    || else_body
                        .as_ref()
                        .map_or(false, |body| self.body_has_random(body))
            }
            Stmt::Try { action, body, .. } => {
                self.expr_has_random(action) || self.body_has_random(body)
            }
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => {
                branches.iter().any(|branch| {
                    self.expr_has_random(&branch.condition) || self.body_has_random(&branch.body)
                }) || self.body_has_random(else_body)
            }
            Stmt::Repeat { body, .. } => self.body_has_random(body),
            Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => self.body_has_random(body),
            Stmt::Hook { body, .. } => self.body_has_random(body),
            Stmt::HookWhenBecomes {
                condition, body, ..
            }
            | Stmt::HookWhile {
                condition, body, ..
            } => self.expr_has_random(condition) || self.body_has_random(body),
            Stmt::While {
                condition, body, ..
            } => self.expr_has_random(condition) || self.body_has_random(body),
            Stmt::ForEach { iterable, body, .. } => {
                self.expr_has_random(iterable) || self.body_has_random(body)
            }
            Stmt::Quantifier { body, .. } => self.body_has_random(body),
            Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => false,
            Stmt::Contract {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.expr_has_random(condition)
                    || self.body_has_random(else_body)
                    || then_body
                        .as_ref()
                        .map_or(false, |body| self.body_has_random(body))
            }
            Stmt::Guard {
                condition, body, ..
            } => self.expr_has_random(condition) || self.body_has_random(body),
            Stmt::Mutate { .. } => false,
            Stmt::MetaBlock { .. } => false,
            Stmt::PublicObservation { fields, .. } => fields
                .iter()
                .any(|field| self.expr_has_random(&field.value)),
            Stmt::Pragma { .. } => false,
        }
    }

    pub(super) fn stmt_has_show(&self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::SumDefinition { .. } => false,
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                self.expr_has_show(subject)
                    || arms.iter().any(|arm| self.body_has_show(&arm.body))
                    || default_body.as_ref().map_or(false, |body| self.body_has_show(body))
            }
            Stmt::Show { .. } | Stmt::Inspect { .. } => true,
            Stmt::DeclBlock { items, .. } => items.iter().any(|item| {
                item.value
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_show(expr))
            }),
            Stmt::Definition { value, .. } | Stmt::DerivedBinding {value,..} => self.expr_has_show(value),
            Stmt::ResultFlow {
                producer,
                destination,
                ..
            } => self.expr_has_show(producer) || self.expr_has_show(destination),
            Stmt::Expr { expr, .. } => self.expr_has_show(expr),
            Stmt::Receive {
                condition, body, ..
            } => {
                condition
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_show(expr))
                    || self.body_has_show(body)
            }
            Stmt::Send {
                sender,
                payload,
                receiver,
                ..
            } => {
                sender
                    .as_ref()
                    .map_or(false, |expr| self.expr_has_show(expr))
                    || self.expr_has_show(payload)
                    || self.expr_has_show(receiver)
            }
            Stmt::Return { value, .. } => self.expr_has_show(value),
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.expr_has_show(condition)
                    || self.body_has_show(then_body)
                    || else_body
                        .as_ref()
                        .map_or(false, |body| self.body_has_show(body))
            }
            Stmt::Try { action, body, .. } => {
                self.expr_has_show(action) || self.body_has_show(body)
            }
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => {
                branches.iter().any(|branch| {
                    self.expr_has_show(&branch.condition) || self.body_has_show(&branch.body)
                }) || self.body_has_show(else_body)
            }
            Stmt::Repeat { body, .. } => self.body_has_show(body),
            Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => self.body_has_show(body),
            Stmt::Hook { body, .. } => self.body_has_show(body),
            Stmt::HookWhenBecomes {
                condition, body, ..
            }
            | Stmt::HookWhile {
                condition, body, ..
            } => self.expr_has_show(condition) || self.body_has_show(body),
            Stmt::While {
                condition, body, ..
            } => self.expr_has_show(condition) || self.body_has_show(body),
            Stmt::ForEach { iterable, body, .. } => {
                self.expr_has_show(iterable) || self.body_has_show(body)
            }
            Stmt::Quantifier { body, .. } => self.body_has_show(body),
            Stmt::Contract {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.expr_has_show(condition)
                    || self.body_has_show(else_body)
                    || then_body
                        .as_ref()
                        .map_or(false, |body| self.body_has_show(body))
            }
            Stmt::Guard {
                condition, body, ..
            } => self.expr_has_show(condition) || self.body_has_show(body),
            Stmt::Mutate { target, value, .. } => {
                self.expr_has_show(target) || self.expr_has_show(value)
            }
            Stmt::Finish { .. } | Stmt::Break { .. }
            | Stmt::ContinueLoop { .. }
            | Stmt::MetaBlock { .. }
            | Stmt::Pragma { .. } => false,
            Stmt::PublicObservation { fields, .. } => {
                fields.iter().any(|field| self.expr_has_show(&field.value))
            }
        }
    }

    pub(super) fn expr_has_mutation(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::SumBranchValue {payload,..} => payload.iter().any(|value|self.expr_has_mutation(&value.value)),
            ExprKind::TupleConstructor { elements } => elements.iter().any(|e| self.expr_has_mutation(e)),
            ExprKind::Eval { thunk, .. } => self.expr_exec_has_mutation(thunk),
            ExprKind::Thunk(_) => false,
            ExprKind::FieldAccess { target, .. } => self.expr_has_mutation(target),
            ExprKind::FunctionBlock{statements,result}=>self.body_has_mutation(statements)||self.expr_has_mutation(result),
            ExprKind::SeedLiteral { body, .. } => self.expr_has_mutation(body),
            ExprKind::Call { args, .. } => args.iter().any(|arg| self.expr_has_mutation(&arg.expr)),
            ExprKind::Choice { condition, then_value, else_value } => self.expr_has_mutation(condition) || self.expr_has_mutation(then_value) || self.expr_has_mutation(else_value),
            ExprKind::Infix { left, right, .. } => {
                self.expr_has_mutation(left) || self.expr_has_mutation(right)
            }
            ExprKind::Suffix { value, .. } => self.expr_has_mutation(value),
            ExprKind::Pipe { stages } => stages.iter().any(|stage| self.expr_has_mutation(stage)),
            ExprKind::Pack { fields } => {
                fields.iter().any(|(_, expr)| self.expr_has_mutation(expr))
            }
            ExprKind::Assertion(_) => false,
            ExprKind::Formula(_) => false,
            ExprKind::Template(_) => false,
            ExprKind::TemplateRender { inject, .. } => {
                inject.iter().any(|(_, expr)| self.expr_has_mutation(expr))
            }
            ExprKind::FormulaEval { inject, .. } => {
                inject.iter().any(|(_, expr)| self.expr_has_mutation(expr))
            }
            ExprKind::Nuance { expr, .. } => self.expr_has_mutation(expr),
            ExprKind::CollectionConstructor { elements } => elements.iter().any(|e| self.expr_has_mutation(e)),
            ExprKind::SelectionPlace { target, index } => self.expr_has_mutation(target) || self.expr_has_mutation(index),
            ExprKind::MultiAxisSelection(selection) => selection.children().any(|e| self.expr_has_mutation(e)),
            ExprKind::Tensor(value) => self.expr_has_mutation(value.input()),
            ExprKind::ProductConstruction { fields, .. } => fields.iter().any(|arg| self.expr_has_mutation(&arg.expr)),
            // Every remaining kind is named: a new ExprKind must be placed here on purpose.
            ExprKind::MathematicalSet(_) | ExprKind::Literal(_) | ExprKind::Var(_) | ExprKind::FlowValue
            | ExprKind::StateMachineSpec(_) | ExprKind::StateMachine(_) => false,
        }
    }

    pub(super) fn expr_exec_has_mutation(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Thunk(body) => self.body_has_mutation(body),
            ExprKind::Eval { thunk, .. } => self.expr_exec_has_mutation(thunk),
            _ => self.expr_has_mutation(expr),
        }
    }

    pub(super) fn expr_has_eval_do(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::SumBranchValue {payload,..} => payload.iter().any(|value|self.expr_has_eval_do(&value.value)),
            ExprKind::Eval { thunk, mode } => {
                if matches!(mode, ThunkEvalMode::Do) {
                    return true;
                }
                self.expr_has_eval_do(thunk)
            }
            ExprKind::Thunk(_) => false,
            ExprKind::FieldAccess { target, .. } => self.expr_has_eval_do(target),
            ExprKind::FunctionBlock{statements,result}=>self.body_has_eval_do(statements)||self.expr_has_eval_do(result),
            ExprKind::SeedLiteral { body, .. } => self.expr_has_eval_do(body),
            ExprKind::Call { args, .. } => args.iter().any(|arg| self.expr_has_eval_do(&arg.expr)),
            ExprKind::Choice { condition, then_value, else_value } => self.expr_has_eval_do(condition) || self.expr_has_eval_do(then_value) || self.expr_has_eval_do(else_value),
            ExprKind::Infix { left, right, .. } => {
                self.expr_has_eval_do(left) || self.expr_has_eval_do(right)
            }
            ExprKind::Suffix { value, .. } => self.expr_has_eval_do(value),
            ExprKind::Pipe { stages } => stages.iter().any(|stage| self.expr_has_eval_do(stage)),
            ExprKind::TupleConstructor { elements } => elements.iter().any(|e| self.expr_has_eval_do(e)),
            ExprKind::Pack { fields } => fields.iter().any(|(_, expr)| self.expr_has_eval_do(expr)),
            ExprKind::Assertion(_) => false,
            ExprKind::Formula(_) => false,
            ExprKind::Template(_) => false,
            ExprKind::TemplateRender { inject, .. } => {
                inject.iter().any(|(_, expr)| self.expr_has_eval_do(expr))
            }
            ExprKind::FormulaEval { inject, .. } => {
                inject.iter().any(|(_, expr)| self.expr_has_eval_do(expr))
            }
            ExprKind::Nuance { expr, .. } => self.expr_has_eval_do(expr),
            ExprKind::CollectionConstructor { elements } => elements.iter().any(|e| self.expr_has_eval_do(e)),
            ExprKind::SelectionPlace { target, index } => self.expr_has_eval_do(target) || self.expr_has_eval_do(index),
            ExprKind::MultiAxisSelection(selection) => selection.children().any(|e| self.expr_has_eval_do(e)),
            ExprKind::Tensor(value) => self.expr_has_eval_do(value.input()),
            ExprKind::ProductConstruction { fields, .. } => fields.iter().any(|arg| self.expr_has_eval_do(&arg.expr)),
            // Every remaining kind is named: a new ExprKind must be placed here on purpose.
            ExprKind::MathematicalSet(_) | ExprKind::Literal(_) | ExprKind::Var(_) | ExprKind::FlowValue
            | ExprKind::StateMachineSpec(_) | ExprKind::StateMachine(_) => false,
        }
    }

    pub(super) fn expr_has_random(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::SumBranchValue {payload,..} => payload.iter().any(|value|self.expr_has_random(&value.value)),
            ExprKind::Eval { thunk, .. } => self.expr_exec_has_random(thunk),
            ExprKind::Thunk(_) => false,
            ExprKind::FieldAccess { target, .. } => self.expr_has_random(target),
            ExprKind::FunctionBlock{statements,result}=>self.body_has_random(statements)||self.expr_has_random(result),
            ExprKind::SeedLiteral { body, .. } => self.expr_has_random(body),
            ExprKind::Call { func, args } => {
                if is_random_func(func) {
                    return true;
                }
                args.iter().any(|arg| self.expr_has_random(&arg.expr))
            }
            ExprKind::Choice { condition, then_value, else_value } => self.expr_has_random(condition) || self.expr_has_random(then_value) || self.expr_has_random(else_value),
            ExprKind::Infix { left, right, .. } => {
                self.expr_has_random(left) || self.expr_has_random(right)
            }
            ExprKind::Suffix { value, .. } => self.expr_has_random(value),
            ExprKind::Pipe { stages } => stages.iter().any(|stage| self.expr_has_random(stage)),
            ExprKind::TupleConstructor { elements } => elements.iter().any(|e| self.expr_has_random(e)),
            ExprKind::Pack { fields } => fields.iter().any(|(_, expr)| self.expr_has_random(expr)),
            ExprKind::Assertion(_) => false,
            ExprKind::Formula(_) => false,
            ExprKind::Template(_) => false,
            ExprKind::TemplateRender { inject, .. } => {
                inject.iter().any(|(_, expr)| self.expr_has_random(expr))
            }
            ExprKind::FormulaEval { inject, .. } => {
                inject.iter().any(|(_, expr)| self.expr_has_random(expr))
            }
            ExprKind::Nuance { expr, .. } => self.expr_has_random(expr),
            ExprKind::CollectionConstructor { elements } => elements.iter().any(|e| self.expr_has_random(e)),
            ExprKind::SelectionPlace { target, index } => self.expr_has_random(target) || self.expr_has_random(index),
            ExprKind::MultiAxisSelection(selection) => selection.children().any(|e| self.expr_has_random(e)),
            ExprKind::Tensor(value) => self.expr_has_random(value.input()),
            ExprKind::ProductConstruction { fields, .. } => fields.iter().any(|arg| self.expr_has_random(&arg.expr)),
            // Every remaining kind is named: a new ExprKind must be placed here on purpose.
            ExprKind::MathematicalSet(_) | ExprKind::Literal(_) | ExprKind::Var(_) | ExprKind::FlowValue
            | ExprKind::StateMachineSpec(_) | ExprKind::StateMachine(_) => false,
        }
    }

    pub(super) fn expr_has_show(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::SumBranchValue {payload,..} => payload.iter().any(|value|self.expr_has_show(&value.value)),
            ExprKind::Eval { thunk, .. } => self.expr_exec_has_show(thunk),
            ExprKind::Thunk(_) => false,
            ExprKind::FieldAccess { target, .. } => self.expr_has_show(target),
            ExprKind::FunctionBlock{statements,result}=>self.body_has_show(statements)||self.expr_has_show(result),
            ExprKind::SeedLiteral { body, .. } => self.expr_has_show(body),
            ExprKind::Call { args, .. } => args.iter().any(|arg| self.expr_has_show(&arg.expr)),
            ExprKind::Choice { condition, then_value, else_value } => self.expr_has_show(condition) || self.expr_has_show(then_value) || self.expr_has_show(else_value),
            ExprKind::Infix { left, right, .. } => {
                self.expr_has_show(left) || self.expr_has_show(right)
            }
            ExprKind::Suffix { value, .. } => self.expr_has_show(value),
            ExprKind::Pipe { stages } => stages.iter().any(|stage| self.expr_has_show(stage)),
            ExprKind::TupleConstructor { elements } => elements.iter().any(|e| self.expr_has_show(e)),
            ExprKind::Pack { fields } => fields.iter().any(|(_, expr)| self.expr_has_show(expr)),
            ExprKind::Assertion(_) => false,
            ExprKind::Formula(_) => false,
            ExprKind::Template(_) => false,
            ExprKind::StateMachine(_) => false,
            ExprKind::TemplateRender { inject, .. } | ExprKind::FormulaEval { inject, .. } => {
                inject.iter().any(|(_, expr)| self.expr_has_show(expr))
            }
            ExprKind::Nuance { expr, .. } => self.expr_has_show(expr),
            ExprKind::CollectionConstructor { elements } => elements.iter().any(|e| self.expr_has_show(e)),
            ExprKind::SelectionPlace { target, index } => self.expr_has_show(target) || self.expr_has_show(index),
            ExprKind::MultiAxisSelection(selection) => selection.children().any(|e| self.expr_has_show(e)),
            ExprKind::Tensor(value) => self.expr_has_show(value.input()),
            ExprKind::ProductConstruction { fields, .. } => fields.iter().any(|arg| self.expr_has_show(&arg.expr)),
            // Every remaining kind is named: a new ExprKind must be placed here on purpose.
            ExprKind::MathematicalSet(_) | ExprKind::Literal(_) | ExprKind::Var(_) | ExprKind::FlowValue
            | ExprKind::StateMachineSpec(_) => false,
        }
    }

    pub(super) fn expr_exec_has_show(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Thunk(body) => self.body_has_show(body),
            ExprKind::Eval { thunk, .. } => self.expr_exec_has_show(thunk),
            _ => self.expr_has_show(expr),
        }
    }

    pub(super) fn expr_exec_has_random(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Thunk(body) => self.body_has_random(body),
            ExprKind::Eval { thunk, .. } => self.expr_exec_has_random(thunk),
            _ => self.expr_has_random(expr),
        }
    }

    pub(super) fn parse_at_payload(&mut self, at_end: usize) -> Result<AtSuffix, ParseError> {
        if let TokenKind::StringLit(path) = &self.current().kind {
            let path = path.clone();
            let token = self.advance();
            if token.span.start != at_end {
                return Err(self.error("@ 뒤 자원은 붙여서 써야 합니다"));
            }
            return Ok(AtSuffix::Asset(path));
        }
        let unit = self.parse_unit_chain(at_end)?;
        if unit == "도" && self.source_epoch == SourceEpoch::V25 {
            return Ok(AtSuffix::Unit(unit));
        }
        if !is_known_unit(&unit) && (self.source_epoch != SourceEpoch::V25
            || ddonirang_core::units::linear_unit_expression(&unit).is_none()) {
            return Err(ParseError {
                span: Span::new(at_end, self.previous_span().end),
                message: unknown_unit_message(&unit),
            });
        }
        Ok(AtSuffix::Unit(unit))
    }

    pub(super) fn parse_unit_chain(&mut self, at_end: usize) -> Result<String, ParseError> {
        let current = self.source_epoch == SourceEpoch::V25;
        let outer = current && self.check(&TokenKind::LParen) && self.current().span.start == at_end;
        let mut depth = 0usize;
        let mut out = String::new();
        let mut prev_end = at_end;
        while !self.is_at_end() {
            let token = self.current().clone();
            if token.span.start != prev_end { break; }
            match &token.kind {
                TokenKind::Josa(name) if current && out.is_empty() && name == "도" => out.push_str(name),
                TokenKind::Ident(name) => out.push_str(name),
                TokenKind::Integer(n) => out.push_str(&n.to_string()),
                TokenKind::Caret => out.push('^'),
                TokenKind::Slash => {
                    if current && depth == 0 && !out.is_empty() {
                        let next = self.tokens.get(self.pos + 1);
                        let denominator = next.is_some_and(|next| next.span.start == token.span.end
                            && match &next.kind {
                                TokenKind::Ident(name) => is_known_unit(name),
                                TokenKind::LParen => self.tokens.get(self.pos + 2).is_some_and(|first|
                                    first.span.start == next.span.end && matches!(&first.kind, TokenKind::Ident(name) if is_known_unit(name))),
                                _ => false,
                            });
                        if !denominator || out.contains('/') { break; }
                    }
                    out.push('/');
                }
                TokenKind::Star if depth > 0 => out.push('*'),
                TokenKind::LParen if current && outer && depth == 0 && out.is_empty() => depth = 1,
                TokenKind::LParen if current && depth == usize::from(outer) && out.ends_with('/') => {
                    depth += 1;
                    out.push('(');
                }
                TokenKind::RParen if depth > 0 => {
                    depth -= 1;
                    if outer && depth == 0 {
                        self.advance();
                        break;
                    }
                    out.push(')');
                }
                _ => break,
            }
            prev_end = token.span.end;
            self.advance();
        }
        if out.is_empty() { return Err(self.error("@ 뒤 단위 또는 자원")); }
        if depth != 0 { return Err(self.error("단위의 괄호를 닫아 주세요")); }
        if current && matches!(self.current().kind, TokenKind::Star | TokenKind::Slash) {
            let op = self.current();
            let next = self.tokens.get(self.pos + 1);
            if self.previous_span().end == op.span.start || next.is_some_and(|next| next.span.start == op.span.end) {
                return Err(self.attached_unit_operator(at_end, &out));
            }
        }
        Ok(out)
    }

    fn attached_unit_operator(&self, at_end: usize, unit: &str) -> ParseError {
        let op = self.current();
        let number = value_before_unit(self.source.get(..at_end.saturating_sub(1)).unwrap_or(""));
        let left = self.source.get(at_end..self.previous_span().end).unwrap_or(unit);
        let mut end = op.span.end;
        let mut depth = 0usize;
        let mut start = end;
        for (i, token) in self.tokens.iter().skip(self.pos + 1).enumerate() {
            if i == 0 { start = token.span.start; }
            else if depth == 0 && token.span.start != end { break; }
            match &token.kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen if depth > 0 => depth -= 1,
                TokenKind::Ident(_) | TokenKind::Integer(_) | TokenKind::Float(_) | TokenKind::At
                | TokenKind::Slash | TokenKind::Star | TokenKind::Caret => {}
                TokenKind::Minus if i == 0 || depth > 0 => {}
                TokenKind::Plus if depth > 0 => {}
                _ => break,
            }
            end = token.span.end;
            if i >= 24 { break; }
        }
        let rhs = self.source.get(start..end).filter(|s| depth == 0 && !s.is_empty() && !s.contains(['`', '\n', '"'])).unwrap_or("2");
        let expression = format!("{number}@{left} {} {rhs}", op.raw);
        let product = format!("{unit}{}{rhs}", op.raw);
        let message = if ddonirang_core::units::linear_unit_expression(&product).is_some() {
            let word = if matches!(op.kind, TokenKind::Star) { "곱하려면" } else { "나누려면" };
            let unit_hint = rhs.strip_prefix('(').and_then(|inner| inner.strip_suffix(')'))
                .filter(|inner| !inner.is_empty() && inner.chars().all(char::is_alphabetic))
                .map(|inner| format!("{unit}{}{inner}", op.raw)).unwrap_or(product);
            format!("E_UNIT_OPERATOR_SPACING: 단위 뒤 연산자는 양쪽을 띄우세요. {word} `{expression}`, 단위면 `{number}@({unit_hint})`처럼 적으세요.")
        } else {
            format!("E_UNIT_OPERATOR_SPACING: 단위 뒤 연산자는 양쪽을 띄우세요. `{expression}`처럼 적으세요.")
        };
        ParseError { span: self.to_ast_span(op.span), message }
    }

    pub(super) fn infer_mood_from_suffix(&self) -> Mood {
        let interrogative = ["까", "니", "냐", "나요", "습니까", "인가", "인가요"];
        let suggestive = ["자", "합시다"];
        let imperative = ["해줘", "주세요", "하세요", "해라", "하라", "줘"];
        let exclamative = ["야", "네", "구나"];

        let mut idx = self.pos;
        while idx > 0 {
            idx -= 1;
            match &self.tokens[idx].kind {
                TokenKind::Ident(raw) => {
                    if interrogative.iter().any(|s| raw.ends_with(s)) {
                        return Mood::Interrogative;
                    }
                    if suggestive.iter().any(|s| raw.ends_with(s)) {
                        return Mood::Suggestive;
                    }
                    if imperative.iter().any(|s| raw.ends_with(s)) {
                        return Mood::Imperative;
                    }
                    if exclamative.iter().any(|s| raw.ends_with(s)) {
                        return Mood::Exclamative;
                    }
                    return Mood::Declarative;
                }
                TokenKind::Dot
                | TokenKind::Question
                | TokenKind::Bang
                | TokenKind::Comma
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace => {
                    continue;
                }
                _ => return Mood::Declarative,
            }
        }

        Mood::Declarative
    }

    fn expect_call_pin(&mut self) -> Result<Token, ParseError> {
        if self.j1_executable_type_roles && self.current().raw == "関数" {
            // This spelling is a registered receiving role only in a call.
            // The definition owner still validates the receiving slot.
            return Ok(self.advance());
        }
        let obsolete_asset_label = self.check_ident()
            && term_map::find_fatal_term(&self.current().raw)
                .is_some_and(|entry| entry.code == "TERM-FATAL-001");
        let static_image_call = obsolete_asset_label && self.enclosing_call_is_static_image();
        // `("ㄱ":1) 짝맞춤`: a colon belongs to other languages' maps.
        let map_entry_colon = !self.check_ident()
            && self.pos.checked_sub(1).and_then(|index| self.tokens.get(index))
                .is_some_and(|previous| previous.kind == TokenKind::Colon)
            && self.enclosing_call_is_map();
        self.expect_ident("핀").map_err(|mut error| {
            // A word-map replacement cannot stand in for the declaration's
            // actual pin name; name it only when the call target is visible.
            if static_image_call {
                error.message = "TERM-LINT-01: 치명 금지어 '자산'(TERM-FATAL-001)은 받는자리 이름으로 사용할 수 없습니다. 표준장면.그림의 첫 받는자리는 '그림쓸감='입니다".into();
            } else if obsolete_asset_label {
                error.message = "TERM-LINT-01: 치명 금지어 '자산'(TERM-FATAL-001)은 받는자리 이름으로 사용할 수 없습니다. 이 호출에 등록된 받는자리 이름을 확인하세요".into();
            } else if map_entry_colon {
                error.message = if self.j1_executable_type_roles {
                    r#"짝맞춤은 `:` 없이 열쇠와 값을 쉼표로 번갈아 적습니다. 예: `("a", 1, "b", 2) マップ`"#
                } else {
                    r#"짝맞춤은 `:` 없이 열쇠와 값을 쉼표로 번갈아 적습니다. 예: `("ㄱ", 1, "ㄴ", 2) 짝맞춤`"#
                }.into();
            }
            error
        })
    }

    /// Whether the argument list being read ends in `) 짝맞춤`.
    fn enclosing_call_is_map(&self) -> bool {
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate().skip(self.pos) {
            match token.kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen if depth > 0 => depth -= 1,
                TokenKind::RParen => {
                    return self.tokens.get(index + 1)
                        .is_some_and(|target| matches!(target.raw.as_str(), "짝맞춤" | "マップ"));
                }
                _ => {}
            }
        }
        false
    }

    /// Whether the argument list being read ends in `) 표준장면.그림`.
    fn enclosing_call_is_static_image(&self) -> bool {
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate().skip(self.pos) {
            match token.raw.as_str() {
                "(" => depth += 1,
                ")" if depth > 0 => depth -= 1,
                ")" => {
                    let target: Vec<_> =
                        self.tokens[index + 1..].iter().take(3).map(|next| next.raw.as_str()).collect();
                    return target.first() == Some(&"표준장면.그림")
                        || target == ["표준장면", ".", "그림"];
                }
                _ => {}
            }
        }
        false
    }

    /// A number or a closing delimiter fixes the value boundary. A contiguous Japanese
    /// name is a particle candidate in a call, without reserving that
    /// spelling globally. The owning callable must bind it.
    pub(super) fn implicit_j1_numeric_particle(&self) -> bool {
        self.j1_executable_type_roles
            && self.source_epoch == SourceEpoch::V25
            && matches!(self.current().kind, TokenKind::Ident(_))
            && self.current().raw.chars().next().is_some_and(crate::lexer::is_japanese_name_start)
            && self.pos.checked_sub(1).and_then(|index| self.tokens.get(index))
                .is_some_and(|previous| previous.span.end == self.current().span.start
                    && (matches!(previous.kind, TokenKind::Integer(_) | TokenKind::Float(_))
                        || (matches!(previous.kind, TokenKind::RParen | TokenKind::RBracket | TokenKind::StringLit(_))
                            && matches!(self.current().raw.as_str(),
                                "を" | "に" | "から" | "まで" | "で" | "の" | "が" | "は" | "へ" | "と" | "より" | "も"))))
            && self.tokens.get(self.pos + 1).is_some_and(|next|
                self.token_starts_expr(&next.kind) || matches!(next.kind, TokenKind::Josa(_)))
    }

    pub(super) fn parse_arg_suffix(&mut self) -> Result<ArgSuffix, ParseError> {
        let mut fixed_pin = None;
        let mut josa = None;
        let mut particle_span = None;
        let mut implicit_j1_numeric = false;
        if self.check(&TokenKind::Colon) {
            self.advance();
            let pin_token = self.expect_call_pin()?;
            let mut pin = pin_token.raw.clone();
            let mut pin_end = pin_token.span.end;
            while let TokenKind::Josa(value) = &self.current().kind {
                if self.current().span.start != pin_end {
                    break;
                }
                pin.push_str(value);
                pin_end = self.current().span.end;
                self.advance();
            }
            fixed_pin = Some(pin);
        }
        if self.check(&TokenKind::Tilde) {
            self.advance();
            let token_span = self.to_ast_span(self.current().span);
            josa = Some(self.explicit_call_particle("~ 뒤 조사")?);
            particle_span = Some(token_span);
        } else if let TokenKind::Josa(value) = &self.current().kind {
            josa = Some(value.clone());
            particle_span = Some(self.to_ast_span(self.current().span));
            self.advance();
        } else if self.implicit_j1_numeric_particle() {
            implicit_j1_numeric = true;
            josa = Some(self.current().raw.clone());
            particle_span = Some(self.to_ast_span(self.current().span));
            self.advance();
        }
        if self.check(&TokenKind::At) {
            return Err(self.error("접미 순서는 값@단위/자원:핀~조사 여야 합니다 (@는 :핀 앞)"));
        }
        if self.check(&TokenKind::Colon) {
            return Err(self.error("접미 순서는 값@단위/자원:핀~조사 여야 합니다 (:핀은 ~조사 앞)"));
        }
        if self.check(&TokenKind::Tilde) {
            return Err(self.error("접미 순서는 값@단위/자원:핀~조사 여야 합니다 (~조사는 맨 끝)"));
        }
        let reason = if fixed_pin.is_some() {
            BindingReason::UserFixed
        } else if josa.is_some() {
            BindingReason::Dictionary
        } else {
            BindingReason::Positional
        };
        Ok(ArgSuffix {
            particle_span,
            implicit_j1_numeric,
            josa,
            binding_reason: reason,
            fixed_pin,
        })
    }

    pub(super) fn try_parse_arg_suffix(&mut self) -> Result<Option<ArgSuffix>, ParseError> {
        let colon_starts_pin = self.check(&TokenKind::Colon)
            && self
                .tokens
                .get(self.pos + 1)
                .map(|token| matches!(token.kind, TokenKind::Ident(_) | TokenKind::Josa(_)))
                .unwrap_or(false);
        if !(colon_starts_pin
            || self.check(&TokenKind::Tilde)
            || matches!(self.current().kind, TokenKind::Josa(_))
            || self.implicit_j1_numeric_particle())
        {
            return Ok(None);
        }
        self.parse_arg_suffix().map(Some)
    }

    pub(super) fn bind_arg_with_suffix(&mut self, expr: Expr, suffix: ArgSuffix) -> ArgBinding {
        let id = self.next_id();
        if suffix.implicit_j1_numeric {
            self.implicit_j1_numeric_particles.insert(id);
        }
        if let Some(span) = suffix.particle_span {
            self.authored_particle_spans.insert(id, span);
        }
        ArgBinding {
            id,
            span: expr.span,
            expr,
            josa: suffix.josa,
            resolved_pin: suffix.fixed_pin,
            binding_reason: suffix.binding_reason,
        }
    }

    pub(super) fn try_parse_bare_bound_call(&mut self, first_expr: Expr) -> Result<Expr, ParseError> {
        if self.starts_progression_particle_call() {
            return Ok(first_expr);
        }
        // R1.1 retains the approved postfix value receiver without inventing
        // a josa or a public named pin. Other bare calls keep their grammar.
        if self.source_epoch==SourceEpoch::V25&&matches!(self.current().raw.as_str(),"가리키기"|"읽기") {
            let token=self.advance();
            let span=first_expr.span.merge(&self.to_ast_span(token.span));
            let arg=ArgBinding{id:self.next_id(),span:first_expr.span,expr:first_expr,josa:None,
                resolved_pin:None,binding_reason:BindingReason::Positional};
            return Ok(Expr::new(self.next_id(),span,ExprKind::Call{args:vec![arg],func:token.raw}));
        }
        let checkpoint = self.pos;
        let Some(first_suffix) = self.try_parse_arg_suffix()? else {
            // Keep the complete authored name as the positional candidate.
            // The call resolver checks the owner and pins; ordinary name
            // checking diagnoses an undeclared whole name at its full span.
            if matches!(&first_expr.kind, ExprKind::Var(_)) {
                if self.pos.checked_sub(1).is_some_and(|value|
                    self.single_bare_name_call_position(value, self.pos))
                {
                    if let Some((func, func_span)) = self.parse_call_name()? {
                        let span = first_expr.span.merge(&func_span);
                        self.remember_whole_bare_name(&first_expr);
                        let arg = self.new_arg_binding(first_expr);
                        return self.parsed_source_call(span, vec![arg], func, func_span);
                    }
                }
            }
            return Ok(first_expr);
        };

        let mut args = vec![self.bind_arg_with_suffix(first_expr.clone(), first_suffix)];
        loop {
            let arg_checkpoint = self.pos;
            if !self.token_starts_expr(&self.current().kind) {
                break;
            }
            let expr = self.parse_primary_inner(false)?;
            let Some(suffix) = self.try_parse_arg_suffix()? else {
                self.pos = arg_checkpoint;
                break;
            };
            args.push(self.bind_arg_with_suffix(expr, suffix));
        }

        if let Some((func_name, func_span)) = self.parse_call_name()? {
            let span = args
                .first()
                .map(|arg| arg.span)
                .unwrap_or(first_expr.span)
                .merge(&func_span);
            return self.parsed_source_call(span,args,func_name,func_span);
        }

        self.pos = checkpoint;
        Ok(first_expr)
    }

    pub(super) fn parse_call_arg(&mut self) -> Result<ArgBinding, ParseError> {
        if (self.check_ident() || self.j1_executable_type_roles && self.current().raw == "関数") && self.peek_is_equals() {
            // Only the owning parenthesized coordinate helper has this adopted
            // label. Nested calls cannot inherit the outer call's exception.
            // This admits syntax only; elaboration still checks shadowing and
            // issues the static binding independently.
            let coordinate_input = self.current().raw == "입력" && {
                let mut nesting = Vec::new();
                let mut accepted = false;
                for (offset, token) in self.tokens[self.pos..].iter().enumerate() {
                    match token.kind {
                        TokenKind::LParen => nesting.push(0),
                        TokenKind::LBracket => nesting.push(1),
                        TokenKind::LBrace => nesting.push(2),
                        TokenKind::RParen if nesting.is_empty() => {
                            let name_pos = self.pos + offset + 1;
                            let qualified = self.tokens.get(name_pos..name_pos + 3)
                                .is_some_and(|tail| matches!(tail[1].kind, TokenKind::Dot)
                                    && tail[0].span.end == tail[1].span.start
                                    && tail[1].span.end == tail[2].span.start
                                    && matches!(tail[2].kind, TokenKind::Ident(_) | TokenKind::Josa(_)));
                            accepted = !qualified && self.tokens.get(name_pos)
                                .is_some_and(|next| next.raw == "좌표합성가정짜임"
                                    && matches!(next.kind, TokenKind::Ident(_)));
                            break;
                        }
                        TokenKind::RParen => { if nesting.pop() != Some(0) { break; } }
                        TokenKind::RBracket => { if nesting.pop() != Some(1) { break; } }
                        TokenKind::RBrace => { if nesting.pop() != Some(2) { break; } }
                        _ => {}
                    }
                }
                accepted
            };
            let pin_token = if coordinate_input { self.advance() }
                else { self.expect_call_pin()? };
            let pin_span=self.to_ast_span(pin_token.span);
            let pin = pin_token.name().to_owned();
            self.expect(&TokenKind::Equals, "=")?;
            let arg_expr = self.parse_expr()?;
            let suffix = self.parse_arg_suffix()?;
            if suffix.fixed_pin.is_some() {
                return Err(ParseError { span: pin_span, message: "받는자리 이름은 한 번만 적으세요".into() });
            }
            let id=self.next_id();
            self.authored_pin_label_spans.insert(id,pin_span);
            if suffix.implicit_j1_numeric {
                self.implicit_j1_numeric_particles.insert(id);
            }
            if let Some(span) = suffix.particle_span {
                self.authored_particle_spans.insert(id, span);
            }
            return Ok(ArgBinding {
                id,
                span: arg_expr.span,
                expr: arg_expr,
                josa: suffix.josa,
                resolved_pin: Some(pin),
                binding_reason: BindingReason::UserFixed,
            });
        }
        let arg_expr = self.parse_expr()?;
        let suffix = self.parse_arg_suffix()?;
        Ok(self.bind_arg_with_suffix(arg_expr, suffix))
    }

    fn parse_basic_tensor_element_type(&mut self) -> Result<TypeRef, ParseError> {
        // RD-682 pins this operand to the Basic Tensor V1 Q31.32
        // identity. The same spelling in an ordinary source type
        // resolves to the default scalar numeric profile instead.
        if self.current().raw != "셈수" {
            return Err(self.error(
                "E_TENSOR_ELEMENT_PROFILE_UNSUPPORTED: 기본 텐서 V1의 원소씨에는 고정소수점 판의 셈수만 쓸 수 있습니다"
            ));
        }
        let token = self.advance().clone();
        let span = self.to_ast_span(token.span);
        if let Some(sites) = &mut self.type_reference_sites {
            sites.push(("셈수".into(), span, true));
        }
        Ok(TypeRef::Named("셈수".into()))
    }

    pub(super) fn parse_tensor_type(&mut self) -> Result<TypeRef, ParseError> {
        self.expect(&TokenKind::LParen, "텐서씨 (")?;
        let mut pins = HashSet::new();
        let mut element = None;
        let mut shape = None;
        while !self.check(&TokenKind::RParen) {
            let token = self.expect_ident("텐서씨 이름 핀")?;
            let pin = self.source.get(token.span.start..token.span.end)
                .ok_or_else(|| self.error("텐서씨 핀 원문 범위"))?.to_owned();
            if !pins.insert(pin.clone()) { return Err(self.error("중복 텐서씨 핀")); }
            self.expect(&TokenKind::Equals, "텐서씨 핀 =")?;
            match pin.as_str() {
                "원소씨" => {
                    let kind = self.parse_basic_tensor_element_type()?;
                    element = Some(Box::new(kind));
                }
                "모양" => shape = Some(self.parse_tensor_static_shape()?),
                _ => return Err(self.error("등록되지 않은 텐서씨 핀")),
            }
            if !self.check(&TokenKind::Comma) { break; }
            self.advance();
        }
        self.expect(&TokenKind::RParen, "텐서씨 )")?;
        if self.advance().raw != "텐서씨" { return Err(self.error("정본 텐서씨가 필요합니다")); }
        Ok(TypeRef::Tensor {
            element: element.ok_or_else(|| self.error("텐서씨 원소씨 누락"))?,
            shape: shape.ok_or_else(|| self.error("텐서씨 모양 누락"))?,
        })
    }

    pub(super) fn parse_tensor_static_shape(&mut self) -> Result<Vec<u64>, ParseError> {
        self.expect(&TokenKind::LParen, "정적 모양 (")?;
        let mut axes = Vec::new();
        if self.check(&TokenKind::RParen) { self.advance(); return Ok(axes); }
        loop {
            let token = self.advance();
            if !matches!(token.kind, TokenKind::Integer(_)) || !token.raw.bytes().all(|b| b.is_ascii_digit()) {
                return Err(self.error("Tensor 축은 정적인 음이 아닌 정수여야 합니다"));
            }
            let axis = token.raw.parse::<u64>().map_err(|_| self.error("Tensor 축 범위 초과"))?;
            axes.push(axis);
            if self.check(&TokenKind::Comma) {
                self.advance();
                if self.check(&TokenKind::RParen) { self.advance(); break; }
            } else {
                if axes.len() == 1 { return Err(self.error("rank-1 모양은 (d,)로 적어야 합니다")); }
                self.expect(&TokenKind::RParen, "정적 모양 )")?;
                break;
            }
        }
        if !axes.contains(&0) {
            axes.iter().try_fold(1u64, |n, axis| n.checked_mul(*axis))
                .ok_or_else(|| self.error("Tensor 원소 수 곱셈 범위 초과"))?;
        }
        Ok(axes)
    }

    pub(super) fn parse_tensor_provider(&mut self, provider: &str) -> Result<Expr, ParseError> {
        let start_token = self.expect(&TokenKind::LParen, "(")?;
        let start = self.to_ast_span(start_token.span);
        let mut pins = HashSet::new();
        let mut input = None;
        let mut element_type = None;
        let mut shape = None;
        while !self.check(&TokenKind::RParen) {
            let pin_token = self.expect_ident("Tensor 이름 핀")?;
            // RD-510 pins are exact authored spellings, not dialect aliases.
            let pin = self.source.get(pin_token.span.start..pin_token.span.end)
                .ok_or_else(|| self.error("Tensor 핀 원문 범위를 확인할 수 없습니다"))?
                .to_owned();
            if !pins.insert(pin.clone()) { return Err(self.error("중복 Tensor 핀")); }
            self.expect(&TokenKind::Equals, "Tensor 핀 =")?;
            match (provider, pin.as_str()) {
                ("텐서로", "차림") | ("차림으로", "텐서") => input = Some(Box::new(self.parse_expr()?)),
                ("텐서로", "원소씨") => {
                    let kind = self.parse_basic_tensor_element_type()?;
                    element_type = Some(kind);
                }
                ("텐서로", "모양") => shape = Some(self.parse_tensor_static_shape()?),
                _ => return Err(self.error(&format!("등록되지 않은 Tensor 핀: {provider} / {pin}"))),
            }
            if !self.check(&TokenKind::Comma) { break; }
            self.advance();
        }
        self.expect(&TokenKind::RParen, ")")?;
        let end = self.advance();
        if end.raw != provider { return Err(self.error("정확한 Tensor provider가 필요합니다")); }
        let input = input.ok_or_else(|| self.error("Tensor 입력 핀 누락"))?;
        let value = if provider == "텐서로" {
            TensorProviderExpr::FromCollection {
                input,
                element_type: element_type.ok_or_else(|| self.error("원소씨 핀 누락"))?,
                shape: shape.ok_or_else(|| self.error("모양 핀 누락"))?,
            }
        } else { TensorProviderExpr::ToCollection { input } };
        Ok(Expr::new(self.next_id(), start.merge(&self.to_ast_span(end.span)), ExprKind::Tensor(value)))
    }

    pub(super) fn parse_injection_fields(
        &mut self,
        args: Vec<ArgBinding>,
        span: Span,
    ) -> Result<Vec<(String, Expr)>, ParseError> {
        let mut fields = Vec::new();
        let mut seen = HashSet::new();
        for arg in args {
            if arg.josa.is_some() {
                return Err(ParseError {
                    span,
                    message: "주입은 이름=값 형태만 허용됩니다".to_string(),
                });
            }
            let Some(pin) = arg.resolved_pin else {
                return Err(ParseError {
                    span,
                    message: "주입은 이름=값 형태만 허용됩니다".to_string(),
                });
            };
            if !matches!(arg.binding_reason, BindingReason::UserFixed) {
                return Err(ParseError {
                    span,
                    message: "주입은 이름=값 형태만 허용됩니다".to_string(),
                });
            }
            if seen.contains(&pin) {
                return Err(ParseError {
                    span,
                    message: format!("주입 키 '{}'{particle} 중복되었습니다", pin, particle = crate::name_particle(&pin, "가")),
                });
            }
            seen.insert(pin.clone());
            fields.push((pin, arg.expr));
        }
        Ok(fields)
    }

    pub(super) fn peek_tagged_template(&self) -> bool {
        let Some(t0) = self.tokens.get(self.pos) else {
            return false;
        };
        if !matches!(t0.kind, TokenKind::LParen) {
            return false;
        }
        let Some(t1) = self.tokens.get(self.pos + 1) else {
            return false;
        };
        if !matches!(t1.kind, TokenKind::Atom(_)) {
            return false;
        }
        let Some(t2) = self.tokens.get(self.pos + 2) else {
            return false;
        };
        if !matches!(t2.kind, TokenKind::RParen) {
            return false;
        }
        let Some(t3) = self.tokens.get(self.pos + 3) else {
            return false;
        };
        matches!(t3.kind, TokenKind::TemplateBlock(_))
    }

    pub(super) fn parse_tagged_template(&mut self) -> Result<Expr, ParseError> {
        let lparen = self.expect(&TokenKind::LParen, "(")?;
        let tag_token = self.advance();
        let tag = match tag_token.kind {
            TokenKind::Atom(tag) => tag,
            _ => {
                return Err(ParseError {
                    span: self.to_ast_span(tag_token.span),
                    message: "글무늬 태그는 (#tag) 형태여야 합니다".to_string(),
                })
            }
        };
        self.expect(&TokenKind::RParen, ")")?;
        let template_token = self.advance();
        let TokenKind::TemplateBlock(raw) = &template_token.kind else {
            return Err(ParseError {
                span: self.to_ast_span(template_token.span),
                message: "글무늬 블록이 필요합니다".to_string(),
            });
        };
        let span = self
            .to_ast_span(lparen.span)
            .merge(&self.to_ast_span(template_token.span));
        if tag == "regex" {
            self.require_historical_regex_mode(span)?;
        }
        if self.source_epoch == SourceEpoch::V25 && tag == "또니정규" {
            let normalized = crate::lexer::normalize_regex_template(raw);
            if let Err(error) = crate::regex_ir::RegexIr::parse(&normalized) {
                let body_end = template_token.span.end - 1;
                let body_start = body_end - raw.len();
                let range = if normalized == *raw {
                    error.span
                } else {
                    crate::lexer::authored_template_span(raw, error.span)
                };
                let span = Span::new(body_start + range.start, body_start + range.end);
                return Err(ParseError {
                    span,
                    message: format!("E_REGEX_PATTERN_INVALID: {}", error.reason),
                });
            }
            return Err(ParseError {
                span,
                message: "E_REGEX_PROFILE_UNSUPPORTED: 또니정규 무늬는 이 실행기에서 아직 지원하지 않습니다".into(),
            });
        }
        let template = self.parse_template_block(raw, span, Some(tag))?;
        Ok(Expr::new(
            self.next_id(),
            span,
            ExprKind::Template(template),
        ))
    }

    pub(super) fn peek_tagged_formula(&self) -> bool {
        let Some(t0) = self.tokens.get(self.pos) else {
            return false;
        };
        if !matches!(t0.kind, TokenKind::LParen) {
            return false;
        }
        let Some(t1) = self.tokens.get(self.pos + 1) else {
            return false;
        };
        if !matches!(t1.kind, TokenKind::Atom(_)) {
            return false;
        }
        let Some(t2) = self.tokens.get(self.pos + 2) else {
            return false;
        };
        if !matches!(t2.kind, TokenKind::RParen) {
            return false;
        }
        let Some(t3) = self.tokens.get(self.pos + 3) else {
            return false;
        };
        matches!(t3.kind, TokenKind::FormulaBlock(_))
    }

    pub(super) fn parse_tagged_formula(&mut self) -> Result<Expr, ParseError> {
        let lparen = self.expect(&TokenKind::LParen, "(")?;
        let tag_token = self.advance();
        let tag = match tag_token.kind {
            TokenKind::Atom(tag) => tag,
            _ => {
                return Err(ParseError {
                    span: self.to_ast_span(tag_token.span),
                    message: "수식 태그는 (#tag) 형태여야 합니다".to_string(),
                })
            }
        };
        self.expect(&TokenKind::RParen, ")")?;
        let formula_token = self.advance();
        let TokenKind::FormulaBlock(raw) = &formula_token.kind else {
            return Err(ParseError {
                span: self.to_ast_span(formula_token.span),
                message: "수식 블록이 필요합니다".to_string(),
            });
        };
        let span = self
            .to_ast_span(lparen.span)
            .merge(&self.to_ast_span(formula_token.span));
        let formula = self.parse_formula_block(raw, span, Some(tag), true)?;
        Ok(Expr::new(self.next_id(), span, ExprKind::Formula(formula)))
    }

    pub(super) fn parse_regex_literal_block(
        &mut self,
        ident_span: Span,
    ) -> Result<(RegexLiteral, Span), ParseError> {
        let open = self.expect(&TokenKind::LBrace, "{")?;
        let pattern_token = self.current().clone();
        let pattern = match &pattern_token.kind {
            TokenKind::StringLit(value) => value.clone(),
            _ => {
                return Err(ParseError {
                    span: self.to_ast_span(pattern_token.span),
                    message: "정규식 본문은 첫째 인자로 문자열 패턴이 필요합니다".to_string(),
                })
            }
        };
        self.advance();

        let mut flags = String::new();
        if self.check(&TokenKind::Comma) {
            self.advance();
            let flags_token = self.current().clone();
            flags = match &flags_token.kind {
                TokenKind::StringLit(value) => normalize_regex_flags(value),
                _ => {
                    return Err(ParseError {
                        span: self.to_ast_span(flags_token.span),
                        message: "정규식 둘째 인자는 문자열 깃발이어야 합니다".to_string(),
                    })
                }
            };
            self.advance();
        }

        if self.check(&TokenKind::Comma) {
            return Err(ParseError {
                span: self.current_span(),
                message: "정규식은 패턴과 깃발만 허용됩니다".to_string(),
            });
        }

        let close = self.expect(&TokenKind::RBrace, "}")?;
        let span = ident_span
            .merge(&self.to_ast_span(open.span))
            .merge(&self.to_ast_span(close.span));
        Ok((RegexLiteral { pattern, flags }, span))
    }

    pub(super) fn parse_template_block(
        &self,
        raw: &str,
        span: Span,
        tag: Option<String>,
    ) -> Result<Template, ParseError> {
        let body = self.decode_template_body(raw, span)?;
        let parts = self.parse_template_parts(&body, span)?;
        Ok(Template {
            raw: body,
            parts,
            tag,
        })
    }

    pub(super) fn parse_formula_block(
        &self,
        raw: &str,
        span: Span,
        tag: Option<String>,
        explicit_tag: bool,
    ) -> Result<Formula, ParseError> {
        let body = self.normalize_formula_body(raw);
        let dialect = match tag.as_deref() {
            Some("ascii") => FormulaDialect::Ascii,
            Some("ascii1") => FormulaDialect::Ascii1,
            Some("latex") => FormulaDialect::Latex,
            Some(other) => FormulaDialect::Other(other.to_string()),
            None => FormulaDialect::Ascii,
        };
        if matches!(dialect, FormulaDialect::Ascii | FormulaDialect::Ascii1)
            && !formula_body_is_ascii(&body)
        {
            return Err(ParseError {
                span,
                message: "FATAL:FORMULA_BODY_NONASCII".to_string(),
            });
        }
        Ok(Formula {
            raw: body,
            dialect,
            explicit_tag,
        })
    }

    pub(super) fn parse_state_machine_block(&self, raw: &str, span: Span) -> Result<StateMachine, ParseError> {
        let clauses = split_state_machine_clauses(raw);
        let mut states = Vec::new();
        let mut initial: Option<String> = None;
        let mut transitions = Vec::new();
        let mut checks = Vec::new();

        for clause in clauses {
            if let Some(prefix) = clause.strip_suffix("으로 이뤄짐") {
                if !states.is_empty() {
                    return Err(ParseError {
                        span,
                        message: "상태머신: 상태 선언은 한 번만 허용됩니다".to_string(),
                    });
                }
                states = prefix
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(ToString::to_string)
                    .collect();
                if states.is_empty() {
                    return Err(ParseError {
                        span,
                        message: "상태머신: 하나 이상의 상태가 필요합니다".to_string(),
                    });
                }
                continue;
            }
            if let Some(prefix) = clause.strip_suffix("으로 시작") {
                let name = prefix.trim();
                if name.is_empty() {
                    return Err(ParseError {
                        span,
                        message: "상태머신: 시작 상태 이름이 필요합니다".to_string(),
                    });
                }
                if initial.is_some() {
                    return Err(ParseError { span, message: "상태머신: 시작 상태는 한 번만 적으세요".into() });
                }
                initial = Some(name.to_string());
                continue;
            }
            if let Some(rest) = clause.strip_prefix("바뀔때마다 ") {
                let Some(check) = rest.strip_suffix(" 살피기") else {
                    return Err(ParseError {
                        span,
                        message: "상태머신: 바뀔때마다 절은 '<세움값> 살피기'만 허용됩니다"
                            .to_string(),
                    });
                };
                let check = check.trim();
                if check.is_empty() {
                    return Err(ParseError {
                        span,
                        message: "상태머신: 바뀔때마다 절에는 세움값 이름이 필요합니다".to_string(),
                    });
                }
                checks.push(check.to_string());
                continue;
            }
            if let Some((from, rhs)) = clause.split_once(" 에서 ") {
                if let Some((to, guard_name, action_name)) =
                    parse_state_machine_transition_clause(rhs)
                {
                    let from = from.trim();
                    let to = to.trim();
                    if from.is_empty() || to.is_empty() {
                        return Err(ParseError {
                            span,
                            message: "상태머신: 전이에는 출발/도착 상태가 모두 필요합니다"
                                .to_string(),
                        });
                    }
                    transitions.push(StateTransition {
                        from: from.to_string(),
                        to: to.to_string(),
                        guard_name,
                        action_name,
                    });
                    continue;
                }
            }
            return Err(ParseError {
                span,
                message: format!("상태머신: 해석할 수 없는 절입니다: {}", clause),
            });
        }

        if states.is_empty() {
            return Err(ParseError {
                span,
                message: "상태머신: '으로 이뤄짐' 절이 필요합니다".to_string(),
            });
        }
        let initial = initial.ok_or_else(|| ParseError {
            span,
            message: "상태머신: '으로 시작' 절이 필요합니다".to_string(),
        })?;
        if !states.iter().any(|state| state == &initial) {
            return Err(ParseError {
                span,
                message: format!("E_STATE_UNDECLARED: {}", initial),
            });
        }
        for transition in &transitions {
            if !states.iter().any(|state| state == &transition.from) {
                return Err(ParseError {
                    span,
                    message: format!("E_STATE_UNDECLARED: {}", transition.from),
                });
            }
            if !states.iter().any(|state| state == &transition.to) {
                return Err(ParseError {
                    span,
                    message: format!("E_STATE_UNDECLARED: {}", transition.to),
                });
            }
        }

        Ok(StateMachine {
            states,
            initial,
            transitions,
            on_transition_checks: checks,
        })
    }

    pub(super) fn parse_assertion_block(&self, raw: &str, span: Span) -> Result<Assertion, ParseError> {
        let body_source = raw.replace("\r\n", "\n").replace('\r', "\n");
        let wrapped = format!("검사:셈씨 = {{{}}}", body_source);
        let tokens = Lexer::new(&wrapped).tokenize().map_err(|err| ParseError {
            span,
            message: err.message,
        })?;
        let mut parser = Parser::new_with_mode(tokens, ParseMode::Strict);
        let program = match parser.parse_program(wrapped, "#assertion".to_string()) {
            Ok(program) => program,
            Err(_) => {
                if let Some((lhs, rhs)) = parse_symbolic_equivalence_assertion(&body_source) {
                    return Ok(Assertion {
                        body_source,
                        canon: format!("세움{{수식동치: {} = {}}}", lhs, rhs),
                    });
                }
                if let Some((lhs, rhs)) = parse_symbolic_relation_assertion(&body_source) {
                    return Ok(Assertion {
                        body_source,
                        canon: format!("세움{{수식관계: {} =:= {}}}", lhs, rhs),
                    });
                }
                return Err(ParseError {
                    span,
                    message: "세움: 유효한 본문을 해석할 수 없습니다".to_string(),
                });
            }
        };
        let mut normalizer = Normalizer::new(NormalizationLevel::N1);
        let normalized = normalizer.normalize_program(&program);
        let open = normalized.find('{').ok_or_else(|| ParseError {
            span,
            message: "세움: 본문 시작을 찾을 수 없습니다".to_string(),
        })?;
        let close = normalized.rfind('}').ok_or_else(|| ParseError {
            span,
            message: "세움: 본문 끝을 찾을 수 없습니다".to_string(),
        })?;
        let canon = format!("세움{}", &normalized[open..=close]);
        Ok(Assertion { body_source, canon })
    }

    pub(super) fn normalize_formula_body(&self, raw: &str) -> String {
        raw.replace("\r\n", "\n").replace('\r', "\n")
    }

    pub(super) fn decode_template_body(&self, raw: &str, span: Span) -> Result<String, ParseError> {
        let trimmed = raw.trim();
        if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
            return self.unescape_string_literal(trimmed, span);
        }
        Ok(crate::lexer::normalize_raw_template(raw, false))
    }

    pub(super) fn unescape_string_literal(&self, raw: &str, span: Span) -> Result<String, ParseError> {
        if !raw.starts_with('"') || !raw.ends_with('"') || raw.len() < 2 {
            return Err(ParseError {
                span,
                message: "글무늬 문자열은 \"...\" 형태여야 합니다".to_string(),
            });
        }
        let body = &raw[1..raw.len() - 1];
        let chars: Vec<char> = body.chars().collect();
        let mut out = String::new();
        let mut idx = 0usize;
        while idx < chars.len() {
            let ch = chars[idx];
            if ch == '\\' {
                idx += 1;
                out.push_str(&self.decode_text_escape_chars(&chars, &mut idx, span)?);
                continue;
            }
            out.push(ch);
            idx += 1;
        }
        Ok(out)
    }

    pub(super) fn decode_text_escape_chars(
        &self,
        chars: &[char],
        idx: &mut usize,
        span: Span,
    ) -> Result<String, ParseError> {
        if *idx >= chars.len() {
            return Err(ParseError {
                span,
                message: "글무늬 문자열이 닫히지 않았습니다".to_string(),
            });
        }
        for (surface, value) in [
            ("줄", "\n"),
            ("칸", "\t"),
            ("앞", "\r"),
            ("따옴", "\""),
            ("역빗금", "\\"),
        ] {
            if chars_match_at(chars, *idx, surface) {
                *idx += surface.chars().count();
                return Ok(value.to_string());
            }
        }
        for surface in ["반전끝", "굵게끝", "반전", "굵게", "되돌림"] {
            if chars_match_at(chars, *idx, surface) {
                *idx += surface.chars().count();
                return Ok(format!("\\{}", surface));
            }
        }
        for surface in ["색", "배경"] {
            if chars_match_at(chars, *idx, surface) {
                *idx += surface.chars().count();
                return self.decode_rich_markup_escape_chars(surface, chars, idx, span);
            }
        }
        let ch = chars[*idx];
        match ch {
            'n' => {
                *idx += 1;
                Ok("\n".to_string())
            }
            'r' => {
                *idx += 1;
                Ok("\r".to_string())
            }
            't' => {
                *idx += 1;
                Ok("\t".to_string())
            }
            '"' => {
                *idx += 1;
                Ok("\"".to_string())
            }
            '\\' => {
                *idx += 1;
                Ok("\\".to_string())
            }
            other => Err(ParseError {
                span,
                message: format!("알 수 없는 글 이스케이프: \\{}", other),
            }),
        }
    }

    pub(super) fn decode_rich_markup_escape_chars(
        &self,
        name: &str,
        chars: &[char],
        idx: &mut usize,
        span: Span,
    ) -> Result<String, ParseError> {
        if chars.get(*idx).copied() != Some('{') {
            return Err(ParseError {
                span,
                message: format!("콘솔 {} 표지는 '{{...}}'가 필요합니다", name),
            });
        }
        *idx += 1;
        let mut body = String::new();
        while *idx < chars.len() {
            let ch = chars[*idx];
            *idx += 1;
            if ch == '}' {
                return Ok(format!("\\{}{{{}}}", name, body));
            }
            if ch == '\n' || ch == '\r' {
                return Err(ParseError {
                    span,
                    message: "콘솔 표지 본문이 닫히지 않았습니다".to_string(),
                });
            }
            body.push(ch);
        }
        Err(ParseError {
            span,
            message: "콘솔 표지 본문이 닫히지 않았습니다".to_string(),
        })
    }

    pub(super) fn parse_template_parts(
        &self,
        body: &str,
        span: Span,
    ) -> Result<Vec<TemplatePart>, ParseError> {
        let mut parts = Vec::new();
        let mut buf = String::new();
        let mut chars = body.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '{' {
                if matches!(chars.peek(), Some('{')) {
                    chars.next();
                    buf.push('{');
                    continue;
                }
                if !buf.is_empty() {
                    parts.push(TemplatePart::Text(std::mem::take(&mut buf)));
                }
                let mut placeholder = String::new();
                let mut closed = false;
                while let Some(pc) = chars.next() {
                    if pc == '}' {
                        closed = true;
                        break;
                    }
                    if pc == '{' {
                        return Err(ParseError {
                            span,
                            message: "글무늬 자리표시자 안에는 '{'를 사용할 수 없습니다"
                                .to_string(),
                        });
                    }
                    placeholder.push(pc);
                }
                if !closed {
                    return Err(ParseError {
                        span,
                        message: "글무늬 자리표시자가 닫히지 않았습니다".to_string(),
                    });
                }
                let placeholder = placeholder.trim();
                if placeholder.is_empty() {
                    return Err(ParseError {
                        span,
                        message: "글무늬 자리표시자 키가 비었습니다".to_string(),
                    });
                }
                let (path, format) = if let Some((left, right)) = placeholder.split_once('|') {
                    let format_raw = right.trim();
                    if !format_raw.starts_with('@') {
                        return Err(ParseError {
                            span,
                            message: "글무늬 자리표시자 포맷은 @로 시작해야 합니다".to_string(),
                        });
                    }
                    let format = self.parse_template_format(&format_raw[1..], span)?;
                    (left.trim(), Some(format))
                } else {
                    (placeholder, None)
                };
                let path = self.parse_template_path(path, span)?;
                parts.push(TemplatePart::Placeholder(TemplatePlaceholder {
                    path,
                    format,
                }));
                continue;
            }
            if ch == '}' {
                if matches!(chars.peek(), Some('}')) {
                    chars.next();
                    buf.push('}');
                    continue;
                }
                return Err(ParseError {
                    span,
                    message: "글무늬 본문에 '}'가 잘못 쓰였습니다".to_string(),
                });
            }
            buf.push(ch);
        }
        if !buf.is_empty() {
            parts.push(TemplatePart::Text(buf));
        }
        Ok(parts)
    }

    pub(super) fn parse_template_path(&self, raw: &str, span: Span) -> Result<Vec<String>, ParseError> {
        let mut out = Vec::new();
        for seg in raw.split('.') {
            if seg.is_empty() {
                return Err(ParseError {
                    span,
                    message: "글무늬 자리표시자 경로가 비어 있습니다".to_string(),
                });
            }
            if !seg.chars().all(|c| matches!(c, '가'..='힣' | 'ㄱ'..='ㅎ' | 'ㅏ'..='ㅣ' | 'a'..='z' | 'A'..='Z' | '0'..='9' | '_')) {
                return Err(ParseError { span, message: "글무늬 자리표시자 키에는 식별자 문자를 사용해야 합니다".to_string() });
            }
            out.push(seg.to_string());
        }
        Ok(out)
    }

    pub(super) fn parse_template_format(&self, raw: &str, span: Span) -> Result<TemplateFormat, ParseError> {
        if raw.is_empty() {
            return Err(ParseError {
                span,
                message: "글무늬 포맷이 비었습니다".to_string(),
            });
        }
        if let Some(rest) = raw.strip_prefix('.') {
            let mut digits = String::new();
            let mut chars = rest.chars();
            while let Some(ch) = chars.next() {
                if ch.is_ascii_digit() {
                    digits.push(ch);
                } else {
                    let unit: String = std::iter::once(ch).chain(chars).collect();
                    let precision = digits.parse::<u8>().map_err(|_| ParseError {
                        span,
                        message: "글무늬 포맷 소수 자릿수가 올바르지 않습니다".to_string(),
                    })?;
                    if precision > 9 {
                        return Err(ParseError {
                            span,
                            message: "글무늬 포맷 소수 자릿수는 0..9 범위입니다".to_string(),
                        });
                    }
                    return Ok(TemplateFormat {
                        raw: format!("@{}", raw),
                        width: None,
                        zero_pad: false,
                        precision: Some(precision),
                        unit: Some(unit),
                    });
                }
            }
            if digits.is_empty() {
                return Err(ParseError {
                    span,
                    message: "글무늬 포맷 소수 자릿수가 비었습니다".to_string(),
                });
            }
            let precision = digits.parse::<u8>().map_err(|_| ParseError {
                span,
                message: "글무늬 포맷 소수 자릿수가 올바르지 않습니다".to_string(),
            })?;
            if precision > 9 {
                return Err(ParseError {
                    span,
                    message: "글무늬 포맷 소수 자릿수는 0..9 범위입니다".to_string(),
                });
            }
            return Ok(TemplateFormat {
                raw: format!("@{}", raw),
                width: None,
                zero_pad: false,
                precision: Some(precision),
                unit: None,
            });
        }
        let mut zero_pad = false;
        let mut digits = raw;
        if let Some(rest) = raw.strip_prefix('0') {
            zero_pad = true;
            digits = rest;
        }
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return Err(ParseError {
                span,
                message: "글무늬 포맷 폭은 숫자여야 합니다".to_string(),
            });
        }
        let width = digits.parse::<usize>().map_err(|_| ParseError {
            span,
            message: "글무늬 포맷 폭이 올바르지 않습니다".to_string(),
        })?;
        if width < 1 || width > 99 {
            return Err(ParseError {
                span,
                message: "글무늬 포맷 폭은 1..99 범위입니다".to_string(),
            });
        }
        Ok(TemplateFormat {
            raw: format!("@{}", raw),
            width: Some(width),
            zero_pad,
            precision: None,
            unit: None,
        })
    }

}

pub(super) fn unknown_unit_message(unit: &str) -> String {
    let particle = crate::name_particle(&unit, "를");
    let lower = unit.to_lowercase();
    let guide = if is_known_unit(&lower) {
        format!("`@{lower}`처럼 적으세요")
    } else {
        format!("단위 이름을 확인하세요. 돈이나 개수처럼 단위가 없는 것이면 `@{unit}` 부분을 빼세요")
    };
    format!("E_UNIT_UNKNOWN: 단위 '{unit}'{particle} 알 수 없습니다. {guide}")
}

/// The written value that a unit is attached to: `2`, `ㄱ`, `ㄱ[0]` or `(1/3)`.
/// Anything long or unclear is shown as `2`, so the example can be copied.
fn value_before_unit(before: &str) -> &str {
    let (mut depth, mut start) = (0usize, before.len());
    for (index, letter) in before.char_indices().rev() {
        match letter {
            ')' | ']' => depth += 1,
            '(' | '[' if depth > 0 => depth -= 1,
            _ if depth > 0 || letter.is_alphanumeric() || matches!(letter, '_' | '.') => {}
            _ => break,
        }
        start = index;
    }
    let value = &before[start..];
    if depth > 0 || value.is_empty() || value.contains(['`', '\n', '"']) || value.chars().count() > 24 { "2" } else { value }
}
