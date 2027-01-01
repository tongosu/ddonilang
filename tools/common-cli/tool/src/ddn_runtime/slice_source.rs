//! Non-owning source lookup for addresses decoded from a mid-madi payload.

use std::collections::{BTreeMap, btree_map::Entry};

use ddonirang_lang::{Body, CanonProgram, Expr, ExprKind, NodeId, SeedDef, Stmt, TopLevelItem};

enum Node<'a> {
    Body(&'a Body),
    Statement(&'a Stmt),
    Expression(&'a Expr),
}

pub(super) struct SliceSource<'a> {
    source_epoch: ddonirang_lang::SourceEpoch,
    seeds: BTreeMap<NodeId, Option<&'a SeedDef>>,
    bodies: BTreeMap<NodeId, Option<&'a Body>>,
    statements: BTreeMap<NodeId, Option<&'a Stmt>>,
    expressions: BTreeMap<NodeId, Option<&'a Expr>>,
}

fn register<T>(nodes: &mut BTreeMap<NodeId, Option<T>>, id: NodeId, node: T) {
    match nodes.entry(id) {
        Entry::Vacant(entry) => { entry.insert(Some(node)); }
        // An address must resolve uniquely within its source and node kind.
        Entry::Occupied(mut entry) => { entry.insert(None); }
    }
}

impl<'a> SliceSource<'a> {
    pub(super) fn new(program: &'a CanonProgram) -> Self {
        let mut index = Self {
            source_epoch: program.source_epoch,
            seeds: BTreeMap::new(), bodies: BTreeMap::new(),
            statements: BTreeMap::new(), expressions: BTreeMap::new(),
        };
        let mut pending: Vec<_> = program.root_stmts.iter().map(Node::Statement).collect();
        for TopLevelItem::SeedDef(seed) in &program.items {
            register(&mut index.seeds, seed.id, seed);
            pending.extend(seed.body.iter().map(Node::Body));
            pending.extend(seed.params.iter().filter_map(|pin| pin.default_value.as_ref()).map(Node::Expression));
        }
        while let Some(node) = pending.pop() {
            match node {
                Node::Body(body) => {
                    register(&mut index.bodies, body.id, body);
                    pending.extend(body.stmts.iter().map(Node::Statement));
                }
                Node::Statement(stmt) => {
                    register(&mut index.statements, stmt.id(), stmt);
                    statement_children(stmt, &mut pending);
                }
                Node::Expression(expr) => {
                    register(&mut index.expressions, expr.id, expr);
                    expression_children(expr, &mut pending);
                }
            }
        }
        index
    }

    pub(super) fn source_epoch(&self) -> ddonirang_lang::SourceEpoch { self.source_epoch }

    pub(super) fn seed(&self, id: NodeId) -> Option<&'a SeedDef> {
        self.seeds.get(&id).copied().flatten()
    }
    pub(super) fn body(&self, id: NodeId) -> Option<&'a Body> {
        self.bodies.get(&id).copied().flatten()
    }
    pub(super) fn statement(&self, id: NodeId) -> Option<&'a Stmt> {
        self.statements.get(&id).copied().flatten()
    }
    pub(super) fn expression(&self, id: NodeId) -> Option<&'a Expr> {
        self.expressions.get(&id).copied().flatten()
    }

    pub(super) fn anonymous_literal(&self, body_id: NodeId, parameter: &str) -> Option<&'a Expr> {
        let mut matches = self.expressions.values().filter_map(|entry| *entry).filter(|expr|
            matches!(&expr.kind, ExprKind::SeedLiteral { param, body }
                if body.id == body_id && param == parameter));
        let selected = matches.next()?;
        matches.next().is_none().then_some(selected)
    }

    pub(super) fn template(&self, raw: &str, tag: Option<&str>) -> Option<&'a ddonirang_lang::ast::Template> {
        let mut matches = self.expressions.values().filter_map(|entry| *entry).filter_map(|expr|
            match &expr.kind {
                ExprKind::Template(template) | ExprKind::TemplateRender { template, .. }
                    if template.raw == raw && template.tag.as_deref() == tag => Some(template),
                _ => None,
            });
        let selected = matches.next()?;
        matches.all(|candidate| candidate == selected).then_some(selected)
    }

    pub(super) fn assertion(&self, body: &str, canon: &str) -> Option<&'a ddonirang_lang::ast::Assertion> {
        self.expressions.values().filter_map(|entry| *entry).find_map(|expr| match &expr.kind {
            ExprKind::Assertion(assertion) if assertion.body_source == body && assertion.canon == canon => Some(assertion),
            _ => None,
        })
    }
}

fn statement_children<'a>(stmt: &'a Stmt, pending: &mut Vec<Node<'a>>) {
    use Node::{Body, Expression};
    match stmt {
        Stmt::DeclBlock { items, .. } =>
            pending.extend(items.iter().filter_map(|item| item.value.as_ref()).map(Expression)),
        Stmt::DerivedBinding { value, .. } | Stmt::Definition { value, .. }
        | Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. }
        | Stmt::Show { expr: value, .. } | Stmt::Inspect { expr: value, .. } =>
            pending.push(Expression(value)),
        Stmt::Mutate { target, value, .. } =>
            pending.extend([Expression(target), Expression(value)]),
        Stmt::ResultFlow { producer, destination, .. } =>
            pending.extend([Expression(producer), Expression(destination)]),
        Stmt::Receive { sender, condition, body, .. } => {
            pending.extend(sender.iter().chain(condition.iter()).map(Expression));
            pending.push(Body(body));
        }
        Stmt::Send { sender, payload, receiver, .. } => {
            pending.extend(sender.iter().map(Expression));
            pending.extend([Expression(payload), Expression(receiver)]);
        }
        Stmt::PublicObservation { fields, .. } =>
            pending.extend(fields.iter().map(|field| Expression(&field.value))),
        Stmt::SumMatch { subject, arms, default_body, .. } => {
            pending.push(Expression(subject));
            pending.extend(arms.iter().map(|arm| Body(&arm.body)));
            pending.extend(default_body.iter().map(Body));
        }
        Stmt::If { condition, then_body, else_body, .. } => {
            pending.extend([Expression(condition), Body(then_body)]);
            pending.extend(else_body.iter().map(Body));
        }
        Stmt::Contract { condition, then_body, else_body, .. } => {
            pending.extend([Expression(condition), Body(else_body)]);
            pending.extend(then_body.iter().map(Body));
        }
        Stmt::Choose { branches, else_body, .. } => {
            for branch in branches {
                pending.extend([Expression(&branch.condition), Body(&branch.body)]);
            }
            pending.push(Body(else_body));
        }
        Stmt::Try { action: input, body, .. } | Stmt::While { condition: input, body, .. }
        | Stmt::ForEach { iterable: input, body, .. } | Stmt::Guard { condition: input, body, .. }
        | Stmt::HookWhenBecomes { condition: input, body, .. }
        | Stmt::HookWhile { condition: input, body, .. } =>
            pending.extend([Expression(input), Body(body)]),
        Stmt::RequiredBlock { body, recovery, .. } => {
            pending.push(Body(body));
            if let Some(recovery) = recovery { pending.push(Body(recovery)); }
        }
        Stmt::LifecycleBlock { body, .. } | Stmt::Repeat { body, .. } | Stmt::Quantifier { body, .. }
        | Stmt::BeatBlock { body, .. } | Stmt::Hook { body, .. } =>
            pending.push(Body(body)),
        Stmt::MetaBlock { .. } | Stmt::Pragma { .. } | Stmt::SumDefinition { .. }
        | Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
    }
}

fn expression_children<'a>(expr: &'a Expr, pending: &mut Vec<Node<'a>>) {
    use Node::{Body, Expression};
    match &expr.kind {
        ExprKind::Tensor(value) => pending.push(Expression(value.input())),
        ExprKind::MultiAxisSelection(value) => pending.extend(value.children().map(Expression)),
        ExprKind::FieldAccess { target, .. } | ExprKind::SeedLiteral { body: target, .. }
        | ExprKind::Suffix { value: target, .. } | ExprKind::Eval { thunk: target, .. }
        | ExprKind::Nuance { expr: target, .. } => pending.push(Expression(target)),
        ExprKind::Call { args, .. } | ExprKind::ProductConstruction { fields: args, .. } =>
            pending.extend(args.iter().map(|arg| Expression(&arg.expr))),
        ExprKind::SumBranchValue { payload, .. } =>
            pending.extend(payload.iter().map(|arg| Expression(&arg.value))),
        ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements }
        | ExprKind::Pipe { stages: elements } => pending.extend(elements.iter().map(Expression)),
        ExprKind::SelectionPlace { target, index } => pending.extend([Expression(target), Expression(index)]),
        ExprKind::Choice { condition, then_value, else_value } => pending.extend([Expression(condition), Expression(then_value), Expression(else_value)]),
        ExprKind::Infix { left, right, .. } => pending.extend([Expression(left), Expression(right)]),
        ExprKind::FunctionBlock { statements, result } =>
            pending.extend([Body(statements), Expression(result)]),
        ExprKind::Thunk(body) => pending.push(Body(body)),
        ExprKind::Pack { fields } | ExprKind::TemplateRender { inject: fields, .. }
        | ExprKind::FormulaEval { inject: fields, .. } =>
            pending.extend(fields.iter().map(|(_, value)| Expression(value))),
        ExprKind::MathematicalSet(_) | ExprKind::Literal(_) | ExprKind::Var(_) | ExprKind::FlowValue
        | ExprKind::Assertion(_) | ExprKind::StateMachine(_) | ExprKind::StateMachineSpec(_)
        | ExprKind::Formula(_) | ExprKind::Template(_) => {}
    }
}
