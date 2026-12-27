//! Bodies that run where a statement's expression is read: `{ … }하고`, also
//! as a value (`이름 := { … }하고.`, a list cell, an argument), and the value
//! bodies `{ … }한것`, `인것`, `아닌것`, `해서`. One walk finds them for every
//! check that follows names through a statement.
use crate::ast::{Body, Expr, ExprKind, NodeId, Stmt, ThunkEvalMode};

/// How a body found in an expression treats what it binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InPlace {
    /// `{ … }하고`: its statements stand where the statement stands.
    Effect,
    /// `{ … }한것` and its kin: a `:=` in it is its own, and it must not write.
    /// A `{ … }하고` wrapped inside one of its expressions still writes.
    Value,
}

/// Every body that runs in place in the expressions of this one statement, in
/// source order, with the id of its expression. The statement's own bodies
/// (branches, loops, hooks) are not entered, and neither is a body found here:
/// their statements are asked in turn.
pub fn inplace_bodies(statement: &Stmt) -> Vec<(NodeId, InPlace, &Body)> {
    let mut found = Vec::new();
    for expr in statement_expressions(statement) { walk(expr, &mut found); }
    found
}

/// The statements that run where this statement stands, through its in-place
/// bodies. A `:=` of a value body is left out, but what runs inside the value
/// it takes is kept.
pub fn inplace_children(statement: &Stmt) -> Vec<&Stmt> {
    let mut children = Vec::new();
    for (_, kind, body) in inplace_bodies(statement) {
        for child in &body.stmts {
            let local = kind == InPlace::Value
                && matches!(child, Stmt::Definition { .. } | Stmt::DerivedBinding { .. } | Stmt::DeclBlock { .. });
            if local { children.extend(inplace_children(child)); } else { children.push(child); }
        }
    }
    children
}

/// The `{ … }하고` bodies reached from a value body without leaving it: in
/// its expressions and in the branches and loops it holds. What the value
/// body binds itself is not in them.
pub fn effect_bodies_within(body: &Body) -> Vec<&Body> {
    let mut found = Vec::new();
    for statement in &body.stmts {
        for (_, kind, inner) in inplace_bodies(statement) {
            match kind {
                InPlace::Effect => found.push(inner),
                InPlace::Value => found.extend(effect_bodies_within(inner)),
            }
        }
        for inner in statement_bodies(statement) { found.extend(effect_bodies_within(inner)); }
    }
    found
}

/// The bodies a statement holds itself. Every statement is named on purpose.
fn statement_bodies(statement: &Stmt) -> Vec<&Body> {
    match statement {
        Stmt::If { then_body, else_body, .. } => std::iter::once(then_body).chain(else_body).collect(),
        Stmt::Choose { branches, else_body, .. } => branches.iter().map(|branch| &branch.body).chain([else_body]).collect(),
        Stmt::SumMatch { arms, default_body, .. } => arms.iter().map(|arm| &arm.body).chain(default_body).collect(),
        Stmt::Contract { then_body, else_body, .. } => then_body.iter().chain([else_body]).collect(),
        Stmt::ForEach { body, .. } | Stmt::While { body, .. } | Stmt::Repeat { body, .. } | Stmt::Guard { body, .. }
        | Stmt::Hook { body, .. } | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. }
        | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. }
        | Stmt::Quantifier { body, .. } | Stmt::Try { body, .. } | Stmt::Receive { body, .. } => vec![body],
        Stmt::DerivedBinding { .. } | Stmt::SumDefinition { .. } | Stmt::DeclBlock { .. } | Stmt::Definition { .. }
        | Stmt::Expr { .. } | Stmt::Mutate { .. } | Stmt::ResultFlow { .. } | Stmt::Send { .. } | Stmt::Show { .. }
        | Stmt::Inspect { .. } | Stmt::PublicObservation { .. } | Stmt::MetaBlock { .. } | Stmt::Pragma { .. }
        | Stmt::Finish { .. } | Stmt::Return { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => Vec::new(),
    }
}

/// The expressions a statement holds outside its bodies. Every statement is
/// named on purpose: a new kind must say where its expressions are.
fn statement_expressions(statement: &Stmt) -> Vec<&Expr> {
    match statement {
        Stmt::DeclBlock { items, .. } => items.iter().filter_map(|item| item.value.as_ref()).collect(),
        Stmt::DerivedBinding { value, .. } | Stmt::Definition { value, .. } | Stmt::Return { value, .. }
        | Stmt::Expr { expr: value, .. } | Stmt::Show { expr: value, .. } | Stmt::Inspect { expr: value, .. } => vec![value],
        Stmt::Mutate { target, value, .. } => vec![value, target],
        Stmt::ResultFlow { producer, destination, .. } => vec![producer, destination],
        Stmt::Receive { sender, condition, .. } => sender.iter().chain(condition).collect(),
        Stmt::Send { sender, payload, receiver, .. } => sender.iter().chain([payload, receiver]).collect(),
        Stmt::PublicObservation { fields, .. } => fields.iter().map(|field| &field.value).collect(),
        Stmt::Choose { branches, .. } => branches.iter().map(|branch| &branch.condition).collect(),
        Stmt::SumMatch { subject: input, .. } | Stmt::If { condition: input, .. } | Stmt::Contract { condition: input, .. }
        | Stmt::Try { action: input, .. } | Stmt::While { condition: input, .. } | Stmt::ForEach { iterable: input, .. }
        | Stmt::Guard { condition: input, .. } | Stmt::HookWhenBecomes { condition: input, .. }
        | Stmt::HookWhile { condition: input, .. } => vec![input],
        Stmt::LifecycleBlock { .. } | Stmt::Repeat { .. } | Stmt::Quantifier { .. } | Stmt::RequiredBlock { .. }
        | Stmt::BeatBlock { .. } | Stmt::Hook { .. } | Stmt::MetaBlock { .. } | Stmt::Pragma { .. }
        | Stmt::SumDefinition { .. } | Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => Vec::new(),
    }
}

/// Every expression kind is named for the same reason as the statements.
fn walk<'a>(expr: &'a Expr, found: &mut Vec<(NodeId, InPlace, &'a Body)>) {
    match &expr.kind {
        ExprKind::Eval { thunk, mode } => match &thunk.kind {
            ExprKind::Thunk(body) => {
                let kind = if matches!(mode, ThunkEvalMode::Do) { InPlace::Effect } else { InPlace::Value };
                found.push((expr.id, kind, body));
            }
            _ => walk(thunk, found),
        },
        // A block kept as a value and the body of a function value run where
        // they are called, not here.
        ExprKind::Thunk(_) | ExprKind::SeedLiteral { .. } | ExprKind::FunctionBlock { .. } => {}
        ExprKind::Suffix { value: inner, .. } | ExprKind::Nuance { expr: inner, .. }
        | ExprKind::FieldAccess { target: inner, .. } => walk(inner, found),
        ExprKind::Call { args, .. } | ExprKind::ProductConstruction { fields: args, .. } =>
            for arg in args { walk(&arg.expr, found); },
        ExprKind::SumBranchValue { payload, .. } => for field in payload { walk(&field.value, found); },
        ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements }
        | ExprKind::Pipe { stages: elements } => for element in elements { walk(element, found); },
        ExprKind::Pack { fields } | ExprKind::TemplateRender { inject: fields, .. }
        | ExprKind::FormulaEval { inject: fields, .. } => for (_, value) in fields { walk(value, found); },
        ExprKind::SelectionPlace { target, index } => { walk(target, found); walk(index, found); }
        ExprKind::Choice { condition, then_value, else_value } => { walk(condition, found); walk(then_value, found); walk(else_value, found); }
        ExprKind::Infix { left, right, .. } => { walk(left, found); walk(right, found); }
        ExprKind::MultiAxisSelection(selection) => for child in selection.children() { walk(child, found); },
        ExprKind::Tensor(provider) => walk(provider.input(), found),
        ExprKind::Literal(_) | ExprKind::Var(_) | ExprKind::FlowValue | ExprKind::MathematicalSet(_)
        | ExprKind::Assertion(_) | ExprKind::StateMachine(_) | ExprKind::StateMachineSpec(_)
        | ExprKind::Formula(_) | ExprKind::Template(_) => {}
    }
}
