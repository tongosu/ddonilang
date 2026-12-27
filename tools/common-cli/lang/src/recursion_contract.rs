use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::ast::*;
use crate::ParseError;

mod integer_decrease;
use integer_decrease::{Decrease, Facts, Integer};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Criterion(NodeId),
    Child { criterion: NodeId, binder: NodeId },
    Other,
}

struct Edge {
    call: NodeId,
    target: NodeId,
    span: Span,
    decrease: Option<StrictChildArgument>,
    integer_decrease: Option<Decrease>,
}

struct StrictChildArgument {
    source_pin: NodeId,
    target_pin: NodeId,
    binder: NodeId,
}

#[derive(Debug)]
pub struct StructuralRecursionEvidence {
    from: NodeId,
    to: NodeId,
    call: NodeId,
    span: Span,
    source_pin: NodeId,
    target_pin: NodeId,
    binder: NodeId,
}

impl StructuralRecursionEvidence {
    pub fn caller(&self) -> NodeId { self.from }
    pub fn callee(&self) -> NodeId { self.to }
    pub fn call(&self) -> NodeId { self.call }
    pub fn span(&self) -> Span { self.span }
    pub fn source_pin(&self) -> NodeId { self.source_pin }
    pub fn target_pin(&self) -> NodeId { self.target_pin }
    pub fn child_binder(&self) -> NodeId { self.binder }
}

#[derive(Clone, Default)]
struct Bindings {
    names: HashMap<String, Binding>,
    flow: Option<Binding>,
    integers: Facts,
    /// Names introduced by `:=` that still stand for the value they copied.
    copies: HashSet<String>,
}

impl Bindings {
    fn read(&self, value: &Expr) -> Binding {
        match &value.kind {
            ExprKind::Var(name) => self.names.get(name).copied().unwrap_or(Binding::Other),
            ExprKind::FlowValue => self.flow.unwrap_or(Binding::Other),
            _ => Binding::Other,
        }
    }

    /// Introduce `name`, ending any copy of that spelling in this scope.
    fn bind(&mut self, name: String, binding: Binding) {
        self.copies.remove(&name);
        self.names.insert(name, binding);
    }

    /// Introduce `name := value.`. The name may be written later, so it stands
    /// for the copied child only while `copies` says nothing writes it.
    fn bind_copy(&mut self, name: &str, value: &Expr, copies: &Copies) {
        let binding = self.read(value);
        if matches!(binding, Binding::Other) || !copies.follows(name) {
            return self.bind(name.to_owned(), Binding::Other);
        }
        self.names.insert(name.to_owned(), binding);
        self.copies.insert(name.to_owned());
    }
}

/// Which `:=` names may stand for the value they copied. A name written
/// anywhere in the definition is dropped and the definition is read again, so
/// a write in a later pass of a loop cannot keep earlier evidence.
#[derive(Default)]
struct Copies {
    disabled: bool,
    written: HashSet<String>,
    found: std::cell::RefCell<HashSet<String>>,
}

impl Copies {
    fn follows(&self, name: &str) -> bool { !self.disabled && !self.written.contains(name) }
}

struct StaticRecursion<'a> {
    program: &'a CanonProgram,
    definitions: BTreeMap<NodeId, &'a SeedDef>,
    surfaces: HashMap<String, Vec<NodeId>>,
    sum_declarations: HashMap<&'a str, Option<&'a [SumBranchDecl]>>,
}

fn fail(span: Span, message: impl Into<String>) -> ParseError {
    ParseError { span, message: message.into() }
}

pub(crate) fn validate(program: &CanonProgram) -> Result<(), ParseError> {
    checked_structural_recursion(program).map(drop)
}

/// Compiler-local evidence for actual cyclic edges. This is source decrease
/// evidence; it does not stand for an admitted recursor or a kernel term.
pub fn checked_structural_recursion(program: &CanonProgram) -> Result<Vec<StructuralRecursionEvidence>, ParseError> {
    if !program.items.iter().any(|TopLevelItem::SeedDef(seed)| seed.recursion_contract.is_some()) {
        return Ok(Vec::new());
    }
    let definitions: BTreeMap<_, _> = program.items.iter().map(|TopLevelItem::SeedDef(seed)| (seed.id, seed)).collect();
    let mut pending: BTreeSet<_> = definitions.values().filter(|seed| seed.recursion_contract.is_some())
        .map(|seed| seed.id).collect();
    let mut surfaces: HashMap<String, Vec<NodeId>> = HashMap::new();
    for seed in definitions.values() {
        for name in seed.callable_surface_names() {
            let ids = surfaces.entry(name).or_default();
            if !ids.contains(&seed.id) {
                ids.push(seed.id);
            }
        }
    }
    let mut sum_declarations = HashMap::new();
    for statement in &program.root_stmts {
        if let Stmt::SumDefinition { name, branches, .. } = statement {
            sum_declarations.entry(name.as_str()).and_modify(|entry| *entry = None)
                .or_insert(Some(branches.as_slice()));
        }
    }
    let verifier = StaticRecursion { program, definitions, surfaces, sum_declarations };
    let mut graph = BTreeMap::new();
    while let Some(owner) = pending.pop_first() {
        let seed = verifier.definitions[&owner];
        let edges = verifier.edges(seed)?;
        pending.extend(edges.iter().map(|edge| edge.target)
            .filter(|target| *target != owner && !graph.contains_key(target)));
        graph.insert(owner, edges);
    }
    let mut evidence = Vec::new();
    for (&owner, edges) in &graph {
        for edge in edges {
            if !path_exists(&graph, edge.target, owner) {
                continue;
            }
            if let Some(check) = edge.integer_decrease {
                match check {
                    Decrease::Proved => continue,
                    Decrease::Violation => return Err(fail(edge.span,
                        "E_RECURSION_DECREASE_VIOLATION: 바닥 기준값이 줄지 않거나 새 값이 음수입니다")),
                    Decrease::Unproved => return Err(fail(edge.span,
                        "E_RECURSION_DECREASE_UNPROVED: 두 값이 0 이상 정수이고 새 값이 더 작은지 확인할 수 없습니다")),
                }
            }
            let decrease = edge.decrease.as_ref().ok_or_else(|| fail(edge.span,
                "E_RECURSION_DECREASE: 순환 호출에는 양쪽 정의의 기준 핀이 있어야 하며 실제로 고른 구조 자식만 그 자리에 넘길 수 있습니다. 갈래에서 꺼낸 이름을 그대로 넘기세요. 예: `((앞=꼬리) 길이기)`"))?;
            evidence.push(StructuralRecursionEvidence {
                from: owner, to: edge.target, call: edge.call, span: edge.span,
                source_pin: decrease.source_pin, target_pin: decrease.target_pin,
                binder: decrease.binder,
            });
        }
    }
    Ok(evidence)
}

fn path_exists(graph: &BTreeMap<NodeId, Vec<Edge>>, start: NodeId, target: NodeId) -> bool {
    let mut pending = vec![start];
    let mut seen = BTreeSet::new();
    while let Some(node) = pending.pop() {
        if node == target {
            return true;
        }
        if seen.insert(node) {
            pending.extend(graph.get(&node).into_iter().flatten().map(|edge| edge.target));
        }
    }
    false
}

impl StaticRecursion<'_> {
    fn edges(&self, seed: &SeedDef) -> Result<Vec<Edge>, ParseError> {
        let numeric = if let Some(RecursionContract { decrease: RecursionDecrease::WellFounded { relation }, span, .. }) = &seed.recursion_contract {
            if relation.is_some() || !integer_decrease::default_relation_is_sealed() {
                return Err(fail(*span, format!(
                    "E_RECURSION_RELATION_UNSEALED: 봉인된 바닥 관계를 확인할 수 없습니다: {}",
                    relation.as_deref().unwrap_or("기본 관계"),
                )));
            }
            true
        } else {
            false
        };
        let body = seed.body.as_ref().ok_or_else(|| fail(seed.span,
            "E_RECURSION_BODY_REQUIRED: 정적 되부름을 확인할 본문이 필요합니다"))?;
        let local_name = |pin: &ParamPin| {
            seed.proof_header.as_ref().and_then(|header| header.evidence_bindings.iter()
                .find(|binding| binding.public_pin == pin.pin_name))
                .map_or_else(|| pin.pin_name.clone(), |binding| binding.local_name.clone())
        };
        let mut bindings = Bindings::default();
        for pin in &seed.params {
            let name = local_name(pin);
            if bindings.names.insert(name.clone(), Binding::Other).is_some() {
                return Err(fail(pin.span, "E_RECURSION_CRITERION_PIN: 기준을 검사할 받는자리 이름이 겹칩니다"));
            }
            if numeric && integer_decrease::integer_pin(&pin.type_ref) {
                bindings.integers.pin(name, pin.id);
            }
        }
        if let Some(contract) = &seed.recursion_contract {
            let criterion = seed.params.iter().find(|pin| {
                pin.id == contract.criterion_pin && pin.pin_name == contract.criterion_name
                    && !pin.optional && pin.default_value.is_none()
            }).ok_or_else(|| fail(contract.span, "E_RECURSION_CRITERION_PIN: 기준은 실제 정의 머리에서 항상 들어오는 받는자리여야 합니다"))?;
            if numeric && !integer_decrease::integer_pin(&criterion.type_ref) {
                return Err(fail(criterion.span,
                    "E_RECURSION_RELATION_PIN_TYPE: 바닥의 기본 관계에는 정수 씨 받는자리가 필요합니다"));
            }
            bindings.names.insert(local_name(criterion), Binding::Criterion(criterion.id));
        }
        let mut copies = Copies::default();
        loop {
            let mut edges = Vec::new();
            let read = self.body(seed, body, bindings.clone(), &mut edges, &copies);
            let found = std::mem::take(&mut *copies.found.borrow_mut());
            if !found.is_empty() {
                copies.written.extend(found);
            } else if read.is_ok() || copies.disabled {
                return read.map(|()| edges);
            } else {
                // Keep the diagnostic that a definition without copies has.
                copies.disabled = true;
            }
        }
    }

    fn body(
        &self, seed: &SeedDef, body: &Body, mut bindings: Bindings, edges: &mut Vec<Edge>,
        copies: &Copies,
    ) -> Result<(), ParseError> {
        for stmt in &body.stmts {
            match stmt {
                Stmt::Definition { name, value, reaction: None, .. } => {
                    self.expression(seed, value, &bindings, edges, copies)?;
                    if uses_well_founded(seed) {
                        if bindings.integers.has_name(name) {
                            return Err(fail(value.span,
                                "E_RECURSION_STATIC_WRITE: 바닥 증명에 사용한 이름을 다시 정의할 수 없습니다"));
                        }
                        let proof_value = self.integer_value(value, &bindings);
                        bindings.integers.define(name.clone(), proof_value);
                    }
                    bindings.bind_copy(name, value, copies);
                }
                Stmt::DeclBlock { items, .. } => {
                    for item in items {
                        if let Some(value) = &item.value {
                            self.expression(seed, value, &bindings, edges, copies)?;
                        }
                        if bindings.integers.has_name(&item.name) {
                            return Err(fail(body.span,
                                "E_RECURSION_STATIC_WRITE: 바닥 증명에 사용한 이름을 다시 선언할 수 없습니다"));
                        }
                        match (&item.kind, &item.value) {
                            (DeclKind::Butbak, Some(value)) => {
                                let binding = bindings.read(value);
                                bindings.bind(item.name.clone(), binding);
                            }
                            (_, Some(value)) => bindings.bind_copy(&item.name, value, copies),
                            _ => bindings.bind(item.name.clone(), Binding::Other),
                        }
                    }
                }
                Stmt::Mutate { target, value, span, deferred: false, .. }
                | Stmt::ResultFlow { destination: target, producer: value, span, .. } => {
                    let writable = match &target.kind {
                        ExprKind::Var(name) if bindings.copies.contains(name) => {
                            copies.found.borrow_mut().insert(name.clone());
                            !bindings.integers.has_name(name)
                        }
                        ExprKind::Var(name) => match bindings.names.get(name) {
                            Some(Binding::Other) => !bindings.integers.has_name(name),
                            None => name == &seed.canonical_name,
                            Some(Binding::Criterion(_) | Binding::Child { .. }) => false,
                        },
                        _ => false,
                    };
                    if !writable {
                        return Err(fail(*span, "E_RECURSION_STATIC_WRITE: 기준이나 구조 자식의 결속이 바뀌지 않는지 확인할 수 없습니다"));
                    }
                    self.expression(seed, value, &bindings, edges, copies)?;
                }
                Stmt::Return { value, .. } => self.expression(seed, value, &bindings, edges, copies)?,
                Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
                    self.expression(seed, expr, &bindings, edges, copies)?;
                }
                Stmt::If { condition, then_body, else_body, .. } => {
                    self.expression(seed, condition, &bindings, edges, copies)?;
                    let mut then_scope = bindings.clone();
                    then_scope.integers.assume(condition, true);
                    self.body(seed, then_body, then_scope, edges, copies)?;
                    if let Some(other) = else_body {
                        let mut else_scope = bindings.clone();
                        else_scope.integers.assume(condition, false);
                        self.body(seed, other, else_scope, edges, copies)?;
                    }
                }
                Stmt::Choose { branches, else_body, .. } => {
                    for branch in branches {
                        self.expression(seed, &branch.condition, &bindings, edges, copies)?;
                        self.body(seed, &branch.body, bindings.clone(), edges, copies)?;
                    }
                    self.body(seed, else_body, bindings.clone(), edges, copies)?;
                }
                Stmt::Repeat { body, .. } => self.body(seed, body, bindings.clone(), edges, copies)?,
                Stmt::While { condition, body, .. } => {
                    self.expression(seed, condition, &bindings, edges, copies)?;
                    self.body(seed, body, bindings.clone(), edges, copies)?;
                }
                Stmt::ForEach { iterable, item, body, .. } => {
                    self.expression(seed, iterable, &bindings, edges, copies)?;
                    let mut loop_bindings = bindings.clone();
                    if loop_bindings.integers.has_name(item) {
                        return Err(fail(body.span,
                            "E_RECURSION_STATIC_WRITE: 바닥 증명에 사용한 이름과 되풀이 이름이 겹칩니다"));
                    }
                    loop_bindings.bind(item.clone(), Binding::Other);
                    self.body(seed, body, loop_bindings, edges, copies)?;
                }
                Stmt::RequiredBlock { body, single: false, .. } => {
                    self.body(seed, body, bindings.clone(), edges, copies)?;
                }
                Stmt::Try { action, body, .. } => {
                    self.expression(seed, action, &bindings, edges, copies)?;
                    let mut trial_bindings = bindings.clone();
                    if trial_bindings.integers.has_name("그것") {
                        return Err(fail(body.span,
                            "E_RECURSION_STATIC_WRITE: 바닥 증명에 사용한 이름과 그것이 겹칩니다"));
                    }
                    trial_bindings.bind("그것".into(), Binding::Other);
                    self.body(seed, body, trial_bindings, edges, copies)?;
                }
                Stmt::Contract { condition, then_body, else_body, .. } => {
                    self.expression(seed, condition, &bindings, edges, copies)?;
                    self.body(seed, else_body, bindings.clone(), edges, copies)?;
                    if let Some(body) = then_body {
                        self.body(seed, body, bindings.clone(), edges, copies)?;
                    }
                }
                Stmt::Guard { condition, body, .. } => {
                    self.expression(seed, condition, &bindings, edges, copies)?;
                    self.body(seed, body, bindings.clone(), edges, copies)?;
                }
                Stmt::SumMatch { subject, arms, default_body, .. } => {
                    self.expression(seed, subject, &bindings, edges, copies)?;
                    for arm in arms {
                        let mut branch_bindings = bindings.clone();
                        for binder in &arm.binder {
                            let binding = self.structural_child(seed, subject, &bindings, arm, binder);
                            if branch_bindings.integers.has_name(&binder.pin) {
                                return Err(fail(arm.body.span,
                                    "E_RECURSION_STATIC_WRITE: 바닥 증명에 사용한 이름과 갈래 이름이 겹칩니다"));
                            }
                            branch_bindings.bind(binder.pin.clone(), binding);
                        }
                        self.body(seed, &arm.body, branch_bindings, edges, copies)?;
                    }
                    if let Some(other) = default_body {
                        self.body(seed, other, bindings.clone(), edges, copies)?;
                    }
                }
                Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
                _ => return Err(fail(body.span,
                    "E_RECURSION_STATIC_BODY: 이 문장 형태의 모든 호출과 기준 결속을 아직 검사할 수 없습니다")),
            }
        }
        Ok(())
    }

    fn structural_child(
        &self, seed: &SeedDef, subject: &Expr, bindings: &Bindings, arm: &SumMatchArm,
        binder: &SumPatternBinder,
    ) -> Binding {
        let Some(contract) = &seed.recursion_contract else { return Binding::Other };
        let ExprKind::Var(subject_name) = &subject.kind else { return Binding::Other };
        if !matches!(bindings.names.get(subject_name), Some(Binding::Criterion(pin) | Binding::Child { criterion: pin, .. })
            if *pin == contract.criterion_pin) || arm.applied_owner.is_some() || binder.registered_pin_identity.is_some()
        {
            return Binding::Other;
        }
        let Some(criterion) = seed.params.iter().find(|pin| pin.id == contract.criterion_pin) else {
            return Binding::Other;
        };
        if !matches!(&criterion.type_ref, TypeRef::Named(owner) if owner == &arm.owner) {
            return Binding::Other;
        }
        let field = self.sum_declarations.get(arm.owner.as_str()).copied().flatten()
            .and_then(|branches| branches.iter().find(|branch| branch.name == arm.branch))
            .and_then(|branch| branch.payload.iter().find(|pin| pin.binder == binder.pin));
        if field.is_some_and(|field| field.type_ref == criterion.type_ref) {
            Binding::Child { criterion: contract.criterion_pin, binder: binder.id }
        } else {
            Binding::Other
        }
    }

    fn expression(
        &self, seed: &SeedDef, expr: &Expr, bindings: &Bindings, edges: &mut Vec<Edge>,
        copies: &Copies,
    ) -> Result<(), ParseError> {
        match &expr.kind {
            ExprKind::Var(_) | ExprKind::Literal(_) => {}
            ExprKind::FlowValue if bindings.flow.is_some() => {}
            ExprKind::Pipe { stages } => {
                let mut scoped = bindings.clone();
                scoped.flow = None;
                for stage in stages {
                    self.expression(seed, stage, &scoped, edges, copies)?;
                    // Only an actual binding read carries decrease evidence.
                    // A computed stage may replace the runtime flow value.
                    scoped.flow = Some(scoped.read(stage));
                }
            }
            ExprKind::Infix { left, right, .. } => {
                self.expression(seed, left, bindings, edges, copies)?;
                self.expression(seed, right, bindings, edges, copies)?;
            }
            ExprKind::FieldAccess { target, .. } => self.expression(seed, target, bindings, edges, copies)?,
            ExprKind::SelectionPlace { target, index } => {
                self.expression(seed, target, bindings, edges, copies)?;
                self.expression(seed, index, bindings, edges, copies)?;
            }
            ExprKind::MultiAxisSelection(selection) => {
                for child in selection.children() {
                    self.expression(seed, child, bindings, edges, copies)?;
                }
            }
            ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => {
                for element in elements {
                    self.expression(seed, element, bindings, edges, copies)?;
                }
            }
            ExprKind::Pack { fields } => {
                for (_, value) in fields {
                    self.expression(seed, value, bindings, edges, copies)?;
                }
            }
            ExprKind::Suffix { value, .. } => self.expression(seed, value, bindings, edges, copies)?,
            ExprKind::SumBranchValue { payload, .. } => {
                for field in payload {
                    self.expression(seed, &field.value, bindings, edges, copies)?;
                }
            }
            ExprKind::ProductConstruction { fields, .. } => {
                for field in fields {
                    self.expression(seed, &field.expr, bindings, edges, copies)?;
                }
            }
            ExprKind::Tensor(provider) => self.expression(seed, provider.input(), bindings, edges, copies)?,
            ExprKind::Call { args, func } => {
                for arg in args {
                    self.expression(seed, &arg.expr, bindings, edges, copies)?;
                }
                if uses_well_founded(seed) && self.builtin_integer_cast(expr, func, args, bindings) {
                    return Ok(());
                }
                let target = self.call_target(expr, func, bindings)?;
                edges.push(Edge {
                    call: expr.id,
                    target: target.id,
                    span: expr.span,
                    decrease: strict_argument(seed, target, args, bindings),
                    integer_decrease: self.integer_edge(seed, target, args, bindings),
                });
            }
            ExprKind::Eval { thunk, .. } => {
                let ExprKind::Thunk(body) = &thunk.kind else {
                    return Err(fail(expr.span, "E_RECURSION_STATIC_EXPRESSION: 실행할 묶음의 본문을 확인할 수 없습니다"));
                };
                self.body(seed, body, bindings.clone(), edges, copies)?;
            }
            _ => return Err(fail(expr.span,
                "E_RECURSION_STATIC_EXPRESSION: 이 식 형태의 모든 호출과 기준 결속을 아직 검사할 수 없습니다")),
        }
        Ok(())
    }

    fn integer_edge(
        &self, seed: &SeedDef, target: &SeedDef, args: &[ArgBinding], bindings: &Bindings,
    ) -> Option<Decrease> {
        match (uses_well_founded(seed), uses_well_founded(target)) {
            (false, false) => None,
            (true, true) => {
                let from = seed.recursion_contract.as_ref()?.criterion_pin;
                let to = target.recursion_contract.as_ref()?.criterion_pin;
                let next = criterion_argument(target, to, args)
                    .and_then(|arg| self.integer_value(&arg.expr, bindings));
                Some(bindings.integers.decrease(from, next))
            }
            _ => Some(Decrease::Unproved),
        }
    }

    fn integer_value(&self, expr: &Expr, bindings: &Bindings) -> Option<Integer> {
        match &expr.kind {
            ExprKind::Call { func, args } if self.builtin_integer_cast(expr, func, args, bindings) =>
                bindings.integers.exact_quotient(&args[0].expr),
            _ => bindings.integers.read(expr),
        }
    }

    fn builtin_integer_cast(&self, expr: &Expr, name: &str, args: &[ArgBinding], bindings: &Bindings) -> bool {
        name == "바른수" && args.len() == 1 && !bindings.names.contains_key(name)
            && !self.surfaces.contains_key(name)
            && !self.program.origin.authored_call_candidates.contains_key(&expr.id)
            && !self.program.origin.registered_call_candidates.contains_key(&expr.id)
    }

    fn call_target(&self, expr: &Expr, surface: &str, bindings: &Bindings) -> Result<&SeedDef, ParseError> {
        let unresolved = || fail(expr.span, "E_RECURSION_CALL_OWNER: 정적 되부름에서 호출할 실제 정의를 하나로 확인할 수 없습니다");
        if bindings.names.contains_key(surface) {
            return Err(unresolved());
        }
        let mut candidates = self.surfaces.get(surface).into_iter().flatten().copied()
            .filter(|id| [
                self.program.origin.authored_call_candidates.get(&expr.id),
                self.program.origin.registered_call_candidates.get(&expr.id),
            ].into_iter().flatten().all(|ids| ids.contains(id)));
        let target = candidates.next().ok_or_else(&unresolved)?;
        if candidates.next().is_some() {
            return Err(unresolved());
        }
        let seed = self.definitions[&target];
        if !seed.type_params.is_empty()
            || seed.params.iter().any(|pin| pin.optional || pin.default_value.is_some())
        {
            return Err(unresolved());
        }
        Ok(seed)
    }
}

fn uses_well_founded(seed: &SeedDef) -> bool {
    matches!(seed.recursion_contract.as_ref().map(|header| &header.decrease),
        Some(RecursionDecrease::WellFounded { .. }))
}

fn criterion_argument<'a>(target: &SeedDef, criterion: NodeId, args: &'a [ArgBinding]) -> Option<&'a ArgBinding> {
    let mut selected = args.iter().enumerate().filter(|(ordinal, arg)| {
        let pin = match &arg.resolved_pin {
            Some(name) => target.params.iter().find(|pin| &pin.pin_name == name),
            None if arg.josa.is_none() => target.params.get(*ordinal),
            None => None,
        };
        pin.is_some_and(|pin| pin.id == criterion)
    });
    let (_, arg) = selected.next()?;
    if selected.next().is_some() {
        return None;
    }
    Some(arg)
}

fn strict_argument(
    seed: &SeedDef, target: &SeedDef, args: &[ArgBinding], bindings: &Bindings,
) -> Option<StrictChildArgument> {
    let from = seed.recursion_contract.as_ref()?;
    let to = target.recursion_contract.as_ref()?;
    let arg = criterion_argument(target, to.criterion_pin, args)?;
    let Binding::Child { criterion, binder } = bindings.read(&arg.expr) else { return None };
    (criterion == from.criterion_pin).then_some(StrictChildArgument {
        source_pin: criterion, target_pin: to.criterion_pin, binder,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{normalize, parse_v25, NormalizationLevel};

    const CHILD: &str = r#"
목록꼴:고름씨 := {
    $빔.
    $붙임(꼬리:목록꼴).
}.
(되부름=$짜임(기준=앞)) 두고
(앞:목록꼴~을)
길이다{길이기}:바른수:셈씨 := {
    앞에 따라 {
        목록꼴.$빔이면 { 길이다 <- 0. }.
        목록꼴.$붙임(꼬리)이면 { 길이다 <- 1 + ((앞=꼬리) 길이기). }.
    }.
}.
"#;

    #[test]
    fn rd439_integer_default_relation_checks_declared_branch_facts() {
        for source in [
            include_str!("../../tool/tests/fixtures/rd439_well_founded/gcd_remainder.ddn"),
            include_str!("../../tool/tests/fixtures/rd439_well_founded/power_quotient.ddn"),
            include_str!("../../tool/tests/fixtures/rd439_well_founded/countdown.ddn"),
        ] {
            let program = parse_v25(source, "numeric-decrease.ddn").unwrap();
            assert!(checked_structural_recursion(&program).unwrap().is_empty());
        }
    }

    #[test]
    fn rd439_integer_default_relation_distinguishes_violation_proof_and_kind() {
        for (source, code) in [
            (include_str!("../../tool/tests/fixtures/rd439_well_founded/same_value.ddn"), "E_RECURSION_DECREASE_VIOLATION"),
            (include_str!("../../tool/tests/fixtures/rd439_well_founded/increase.ddn"), "E_RECURSION_DECREASE_VIOLATION"),
            (include_str!("../../tool/tests/fixtures/rd439_well_founded/missing_nonnegative_premise.ddn"), "E_RECURSION_DECREASE_UNPROVED"),
            (include_str!("../../tool/tests/fixtures/rd439_well_founded/noninteger_default.ddn"), "E_RECURSION_RELATION_PIN_TYPE"),
        ] {
            let error = parse_v25(source, "bad-numeric-decrease.ddn").unwrap_err();
            assert_eq!(error.code(), code, "{error:?}");
        }
    }

    #[test]
    fn rd439_integer_default_relation_disallows_changed_witness_and_wrong_operands() {
        let countdown = include_str!("../../tool/tests/fixtures/rd439_well_founded/countdown.ddn");
        let bad_delta = countdown.replace("남은 - 1", "남은 - 2");
        assert_eq!(parse_v25(&bad_delta, "subtraction.ddn").unwrap_err().code(), "E_RECURSION_DECREASE_UNPROVED");
        let gcd = include_str!("../../tool/tests/fixtures/rd439_well_founded/gcd_remainder.ddn");
        let wrong_divisor = gcd.replace("앞 % 뒤", "뒤 % 앞");
        assert_eq!(parse_v25(&wrong_divisor, "wrong-divisor.ddn").unwrap_err().code(), "E_RECURSION_DECREASE_UNPROVED");
        let rewritten = gcd.replace("공약수 <- ((앞=뒤", "앞 <- -1. 공약수 <- ((앞=뒤");
        assert!(parse_v25(&rewritten, "mutated-operand.ddn").unwrap_err().message.contains("E_RECURSION_STATIC_WRITE"));
    }

    fn contract(program: &CanonProgram) -> &RecursionContract {
        let TopLevelItem::SeedDef(seed) = &program.items[0];
        let contract = seed.recursion_contract.as_ref().unwrap();
        assert_eq!(contract.criterion_pin, seed.params[0].id);
        contract
    }

    #[test]
    fn rd439_structural_child_is_checked_and_round_trips() {
        let checked = parse_v25(CHILD, "recursion.ddn").unwrap();
        assert!(matches!(contract(&checked).decrease, RecursionDecrease::StructuralChild));
        let edges = checked_structural_recursion(&checked).unwrap();
        let [edge] = edges.as_slice() else { panic!("one reachable cycle") };
        let TopLevelItem::SeedDef(seed) = &checked.items[0];
        let Stmt::SumMatch { arms, .. } = &seed.body.as_ref().unwrap().stmts[0] else { panic!("sum match") };
        assert_eq!(edge.caller(), seed.id);
        assert_eq!(edge.callee(), seed.id);
        assert_eq!(edge.source_pin(), seed.params[0].id);
        assert_eq!(edge.target_pin(), seed.params[0].id);
        assert_eq!(edge.child_binder(), arms[1].binder[0].id);
        let canonical = normalize(&checked, NormalizationLevel::N1);
        let reopened = parse_v25(&canonical, "recursion.ddn").unwrap();
        assert_eq!(contract(&reopened).criterion_name, "앞");
        assert_eq!(normalize(&reopened, NormalizationLevel::N1), canonical);
    }

    #[test]
    fn rd439_descendant_proof_respects_lexical_shadowing() {
        let original = "목록꼴.$붙임(꼬리)이면 { 길이다 <- 1 + ((앞=꼬리) 길이기). }.";
        let blocked = [
            CHILD.replace(original, "목록꼴.$붙임(꼬리)이면 { (참)이면 { 꼬리:목록꼴 := 앞. 길이다 <- 1 + ((앞=꼬리) 길이기). } 아니면 { 길이다 <- 0. }. }."),
            CHILD.replace(original, "목록꼴.$붙임(꼬리)이면 { 꼬리 <- 앞. 길이다 <- 1 + ((앞=꼬리) 길이기). }."),
        ];
        for source in blocked {
            let error = parse_v25(&source, "shadow.ddn").unwrap_err();
            assert!(error.message.contains("E_RECURSION_"), "{error:?}");
        }
    }

    #[test]
    fn rd439_pure_child_copy_preserves_the_original_pattern_binder() {
        let source = CHILD.replace(
            "길이다 <- 1 + ((앞=꼬리) 길이기).",
            "채비 { 복사:목록꼴 := 꼬리. }. 길이다 <- 1 + ((앞=복사) 길이기).",
        );
        let parsed = parse_v25(&source, "copy.ddn").unwrap();
        let evidence = checked_structural_recursion(&parsed).unwrap();
        let TopLevelItem::SeedDef(seed) = &parsed.items[0];
        let Stmt::SumMatch { arms, .. } = &seed.body.as_ref().unwrap().stmts[0] else {
            panic!("sum match");
        };
        assert_eq!(evidence[0].child_binder(), arms[1].binder[0].id);
        let same = source.replace("채비 { 복사:목록꼴 := 꼬리. }.", "채비 { 복사:목록꼴 := 앞. }.");
        let error = parse_v25(&same, "same-copy.ddn").unwrap_err();
        assert!(error.message.contains("E_RECURSION_DECREASE"), "{error:?}");
    }

    #[test]
    fn a_copied_child_counts_only_while_nothing_writes_its_name() {
        let with = |body: &str| CHILD.replace("길이다 <- 1 + ((앞=꼬리) 길이기).", body);
        for body in [
            "복사:목록꼴 := 꼬리. 길이다 <- 1 + ((앞=복사) 길이기).",
            "채비 { 복사 := 꼬리. }. 길이다 <- 1 + ((앞=복사) 길이기).",
            "복사:목록꼴 := 꼬리. 둘째:목록꼴 := 복사. 길이다 <- 1 + ((앞=둘째) 길이기).",
            // The written name is not the one handed to the call.
            "복사:목록꼴 := 꼬리. 다른:목록꼴 := 꼬리. 다른 <- 앞. 길이다 <- 1 + ((앞=복사) 길이기).",
        ] {
            parse_v25(&with(body), "copy.ddn").unwrap_or_else(|error| panic!("{body}\n{}", error.message));
        }
        for body in [
            "복사:목록꼴 := 앞. 길이다 <- 1 + ((앞=복사) 길이기).",
            "복사:목록꼴 := 꼬리. 복사 <- 앞. 길이다 <- 1 + ((앞=복사) 길이기).",
            "복사:목록꼴 := 꼬리. (참)이면 { 복사 <- 앞. }. 길이다 <- 1 + ((앞=복사) 길이기).",
            // The first pass of the loop hands over the child, the second does not.
            "복사:목록꼴 := 꼬리. 길이다 <- 0. (하나) 차림[1, 2]에 대해 { 길이다 <- 길이다 + ((앞=복사) 길이기). 복사 <- 앞. }.",
            "복사:목록꼴 := 꼬리. 둘째:목록꼴 := 복사. 길이다 <- 0. (하나) 차림[1, 2]에 대해 { 길이다 <- 길이다 + ((앞=둘째) 길이기). 둘째 <- 앞. }.",
        ] {
            let error = parse_v25(&with(body), "copy.ddn").err().unwrap_or_else(|| panic!("accepted: {body}"));
            assert!(error.message.contains("E_RECURSION_DECREASE"), "{body}\n{}", error.message);
        }
    }

    #[test]
    fn rd439_nested_statements_check_the_actual_child_at_each_cycle() {
        let recursive_body = "길이다 <- 1 + ((앞=꼬리) 길이기).";
        let bodies = [
            "((앞=꼬리) 길이기) 해보고: { 길이다 <- (그것 + 1). }.",
            "{ 참 }인것 전제하에 아니면 { 길이다 <- 0. } 맞으면 { 길이다 <- 1 + ((앞=꼬리) 길이기). }.",
            "{ 거짓 }인것 전제하에(알림) 아니면 { ((앞=꼬리) 길이기). } 맞으면 { 0. }. 길이다 <- 1.",
            "{ (((앞=꼬리) 길이기) < 0) }인것 늘지켜보고 { }. 길이다 <- 1.",
        ];
        for body in bodies {
            let source = CHILD.replace(recursive_body, body);
            let checked = parse_v25(&source, "nested-recursion.ddn").unwrap();
            assert_eq!(checked_structural_recursion(&checked).unwrap().len(), 1, "{body}");
            let invalid = source.replace("(앞=꼬리)", "(앞=앞)");
            let error = parse_v25(&invalid, "same-value.ddn").unwrap_err();
            assert!(error.message.contains("E_RECURSION_DECREASE"), "{body}: {error:?}");
        }
    }

    #[test]
    fn rd439_checks_explicit_and_injected_child_arguments_in_pipelines() {
        let body = "길이다 <- 1 + ((앞=꼬리) 길이기).";
        let expressions = ["꼬리 해서 () 길이기", "1 해서 (앞=꼬리) 길이기"];
        for expression in expressions {
            let source = CHILD.replace(body, &format!("부분 := ({expression}). 길이다 <- 1."));
            let checked = parse_v25(&source, "flow-child.ddn").unwrap();
            let evidence = checked_structural_recursion(&checked).unwrap();
            let [edge] = evidence.as_slice() else { panic!("one reachable cycle") };
            let TopLevelItem::SeedDef(seed) = &checked.items[0];
            let Stmt::SumMatch { arms, .. } = &seed.body.as_ref().unwrap().stmts[0] else { panic!("sum match") };
            assert_eq!(edge.child_binder(), arms[1].binder[0].id);
            let same = source.replace(expression, &expression.replace("꼬리", "앞"));
            let error = parse_v25(&same, "flow-same.ddn").unwrap_err();
            assert!(error.message.contains("E_RECURSION_DECREASE"), "{error:?}");
        }
    }

    #[test]
    fn rd439_a_computed_pipe_stage_cannot_keep_previous_child_evidence() {
        let source = CHILD.replace(
            "(되부름=$짜임(기준=앞)) 두고",
            "(항목:목록꼴) 그대로꼴:목록꼴:셈씨 := { 그대로꼴 <- 항목. }.\n(되부름=$짜임(기준=앞)) 두고",
        ).replace(
            "길이다 <- 1 + ((앞=꼬리) 길이기).",
            "부분 := (꼬리 해서 (항목=앞) 그대로꼴 해서 () 길이기). 길이다 <- 1.",
        );
        let error = parse_v25(&source, "flow-overwritten.ddn").unwrap_err();
        assert!(error.message.contains("E_RECURSION_DECREASE"), "{error:?}");
    }

    #[test]
    fn rd439_same_value_and_unsealed_relation_are_rejected() {
        for (source, code) in [
            (CHILD.replace("(앞=꼬리)", "(앞=앞)"), "E_RECURSION_DECREASE"),
            (CHILD.replace("$짜임(기준=앞)", "$짜임(기준=꼬리)"), "E_RECURSION_CRITERION_PIN"),
            (CHILD.replace("$짜임(기준=앞)", "$바닥(기준=앞, 관계=미등록)"), "E_RECURSION_RELATION_UNSEALED"),
        ] {
            let error = parse_v25(&source, "recursion.ddn").unwrap_err();
            assert!(error.message.contains(code), "{error:?}");
        }
    }
}
