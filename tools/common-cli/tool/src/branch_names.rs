//! Names that a condition gives a value for the first time.
//!
//! When every branch that can end normally writes the same new name, the name
//! belongs to the body around the condition. Otherwise it ends with its branch.
//! The answer comes from the source alone, so checking and running agree.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ddonirang_lang::ast::NodeId;
use ddonirang_lang::{Body, CanonProgram, Expr, ExprKind, Stmt};

type Names = BTreeSet<String>;

#[derive(Debug, Default)]
pub(crate) struct BranchNames {
    /// What each condition hands to the body around it.
    merged: HashMap<NodeId, Merge>,
    /// How many branch bodies a first write passes through to its owner.
    levels: HashMap<NodeId, usize>,
    /// `{ … }하고.` statements. Such a body is no branch: it runs once where
    /// it stands, so a plain write in it belongs to the body around it.
    through: BTreeSet<NodeId>,
}

#[derive(Debug)]
struct Merge {
    names: Names,
    /// Which branches end normally, in source order; an absent `아니면` counts.
    ending: Vec<bool>,
}

/// What a body has written when it ends normally, or `None` when it cannot.
type Exit = Option<Names>;

impl BranchNames {
    pub(crate) fn of_root(program: &CanonProgram) -> Self {
        let mut found = Self::default();
        found.exit(&program.root_stmts);
        found.levels(&program.root_stmts, &mut Vec::new());
        found
    }

    /// The same joins in the root body and in every callable body.
    pub(crate) fn of_program(program: &CanonProgram) -> Self {
        let mut found = Self::of_root(program);
        for ddonirang_lang::TopLevelItem::SeedDef(seed) in &program.items {
            if let Some(body) = &seed.body { found.exit(&body.stmts); }
        }
        found
    }

    pub(crate) fn merged(&self, condition: NodeId) -> impl Iterator<Item = &String> {
        self.merged.get(&condition).into_iter().flat_map(|merge| &merge.names)
    }

    pub(crate) fn any_merged(&self) -> bool { !self.merged.is_empty() }

    /// Whether control continues after the condition from this branch.
    pub(crate) fn branch_ends(&self, condition: NodeId, branch: usize) -> bool {
        self.merged.get(&condition).is_some_and(|merge| merge.ending.get(branch) == Some(&true))
    }

    pub(crate) fn owner_levels(&self, write: NodeId) -> usize {
        self.levels.get(&write).copied().unwrap_or(0)
    }

    fn exit(&mut self, statements: &[Stmt]) -> Exit {
        let mut written = Names::new();
        let mut defined = Names::new();
        let mut ends = true;
        for statement in statements {
            // A body in an expression runs before the statement that reads
            // it. What it writes first belongs to the body around it.
            for (id, _, body) in crate::source_analysis::inplace_bodies(statement) {
                self.through.insert(id);
                match self.exit(&body.stmts) {
                    Some(inside) => written.extend(inside.into_iter().filter(|name| !defined.contains(name))),
                    None => ends = false,
                }
            }
            match statement {
                Stmt::Definition { name, .. } | Stmt::DerivedBinding { name, .. } => { defined.insert(name.clone()); }
                Stmt::DeclBlock { items, .. } => defined.extend(items.iter().map(|item| item.name.clone())),
                Stmt::Break { .. } | Stmt::ContinueLoop { .. } | Stmt::Return { .. } | Stmt::Finish { .. } => ends = false,
                Stmt::If { id, then_body, else_body, .. } => {
                    let mut exits = vec![self.exit(&then_body.stmts)];
                    exits.push(else_body.as_ref().map_or(Some(Names::new()), |body| self.exit(&body.stmts)));
                    ends &= self.join(*id, exits, &mut written, &defined);
                }
                Stmt::Choose { id, branches, else_body, .. } => {
                    let mut exits: Vec<_> = branches.iter().map(|branch| self.exit(&branch.body.stmts)).collect();
                    exits.push(self.exit(&else_body.stmts));
                    ends &= self.join(*id, exits, &mut written, &defined);
                }
                _ => {
                    if let Some(name) = first_write(statement).filter(|name| !defined.contains(*name)) {
                        written.insert(name.to_owned());
                    }
                    // Conditions inside these bodies still join inside them.
                    for body in inner_bodies(statement) { self.exit(&body.stmts); }
                }
            }
        }
        ends.then_some(written)
    }

    /// Returns whether any branch ends normally.
    fn join(&mut self, id: NodeId, exits: Vec<Exit>, written: &mut Names, defined: &Names) -> bool {
        let ending = exits.iter().map(Option::is_some).collect();
        let Some(mut common) = exits.into_iter().flatten().reduce(|left, right| &left & &right) else { return false; };
        common.retain(|name| !defined.contains(name));
        if !common.is_empty() {
            written.extend(common.iter().cloned());
            self.merged.insert(id, Merge { names: common, ending });
        }
        true
    }

    /// `around` holds the conditions directly around this body, outermost first.
    fn levels(&mut self, statements: &[Stmt], around: &mut Vec<NodeId>) {
        for statement in statements {
            for (id, _, body) in crate::source_analysis::inplace_bodies(statement) {
                around.push(id);
                self.levels(&body.stmts, around);
                around.pop();
            }
            let (id, bodies): (_, Vec<&Body>) = match statement {
                Stmt::If { id, then_body, else_body, .. } => (*id, std::iter::once(then_body).chain(else_body).collect()),
                Stmt::Choose { id, branches, else_body, .. } =>
                    (*id, branches.iter().map(|branch| &branch.body).chain([else_body]).collect()),
                _ => {
                    if let (Some(name), Some(write)) = (first_write(statement), write_id(statement)) {
                        let levels = around.iter().rev()
                            .take_while(|condition| self.through.contains(condition)
                                || self.merged.get(condition).is_some_and(|merge| merge.names.contains(name))).count();
                        if levels > 0 { self.levels.insert(write, levels); }
                    }
                    for body in inner_bodies(statement) { self.levels(&body.stmts, &mut Vec::new()); }
                    continue;
                }
            };
            around.push(id);
            for body in bodies { self.levels(&body.stmts, around); }
            around.pop();
        }
    }
}

fn first_write(statement: &Stmt) -> Option<&str> {
    let target: &Expr = match statement {
        Stmt::Mutate { target, deferred: false, keep_on_failure: None, .. } => target,
        Stmt::ResultFlow { destination, .. } => destination,
        _ => return None,
    };
    match &target.kind { ExprKind::Var(name) => Some(name), _ => None }
}

fn write_id(statement: &Stmt) -> Option<NodeId> {
    match statement { Stmt::Mutate { id, .. } | Stmt::ResultFlow { id, .. } => Some(*id), _ => None }
}

/// Bodies whose own names end with them, whatever happens inside.
fn inner_bodies(statement: &Stmt) -> Vec<&Body> {
    match statement {
        Stmt::ForEach { body, .. } | Stmt::While { body, .. } | Stmt::Repeat { body, .. } | Stmt::Guard { body, .. }
        | Stmt::Hook { body, .. } | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. }
        | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. }
        | Stmt::Quantifier { body, .. } | Stmt::Try { body, .. } | Stmt::Receive { body, .. } => vec![body],
        Stmt::Contract { then_body, else_body, .. } => then_body.iter().chain([else_body]).collect(),
        Stmt::SumMatch { arms, default_body, .. } => arms.iter().map(|arm| &arm.body).chain(default_body).collect(),
        // The branches of a condition join: their callers walk them by name.
        Stmt::If { .. } | Stmt::Choose { .. } => Vec::new(),
        // No body. Every statement is named on purpose: a new kind of
        // statement must say where its body goes before it compiles.
        // The bodies in its expressions are found by `inplace_bodies`.
        Stmt::DerivedBinding { .. } | Stmt::SumDefinition { .. } | Stmt::DeclBlock { .. } | Stmt::Definition { .. }
        | Stmt::Expr { .. } | Stmt::Mutate { .. } | Stmt::ResultFlow { .. } | Stmt::Send { .. } | Stmt::Show { .. } | Stmt::Inspect { .. }
        | Stmt::PublicObservation { .. } | Stmt::MetaBlock { .. } | Stmt::Pragma { .. } | Stmt::Finish { .. }
        | Stmt::Return { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => Vec::new(),
    }
}

/// The kind of body that ends a name written there first. A loop outweighs the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum InnerPlace { Branch, Sum, Loop }

pub(crate) type InnerNames = BTreeMap<String, InnerPlace>;

/// Names that only a branch or loop of the root body writes, with that place.
/// A name with any other possible source is left out.
pub(crate) fn root_inner_names(program: &CanonProgram, merges: &BranchNames) -> InnerNames {
    let mut inner = BTreeMap::new();
    let mut other = Names::new();
    for statement in &program.root_stmts { sort_writes(statement, merges, None, &mut inner, &mut other); }
    for ddonirang_lang::TopLevelItem::SeedDef(seed) in &program.items {
        other.insert(seed.canonical_name.clone());
        if let Some(body) = &seed.body { all_writes(&body.stmts, &mut other); }
    }
    inner.retain(|name, _| !other.contains(name));
    inner
}

fn sort_writes(
    statement: &Stmt, merges: &BranchNames, place: Option<InnerPlace>,
    inner: &mut InnerNames, other: &mut Names,
) {
    // A body in an expression stands where the statement stands.
    for child in crate::source_analysis::inplace_children(statement) { sort_writes(child, merges, place, inner, other); }
    match statement {
        Stmt::If { id, .. } | Stmt::Choose { id, .. } => {
            if place.is_none() { other.extend(merges.merged(*id).cloned()); }
            let bodies: Vec<&Body> = match statement {
                Stmt::If { then_body, else_body, .. } => std::iter::once(then_body).chain(else_body).collect(),
                Stmt::Choose { branches, else_body, .. } => branches.iter().map(|branch| &branch.body).chain([else_body]).collect(),
                _ => Vec::new(),
            };
            for child in bodies.into_iter().flat_map(|body| &body.stmts) { sort_writes(child, merges, place.max(Some(InnerPlace::Branch)), inner, other); }
        }
        Stmt::SumMatch { .. } => for child in inner_bodies(statement).into_iter().flat_map(|body| &body.stmts) {
            sort_writes(child, merges, place.max(Some(InnerPlace::Sum)), inner, other);
        },
        Stmt::ForEach { body, .. } | Stmt::While { body, .. } | Stmt::Repeat { body, .. } => {
            for child in &body.stmts { sort_writes(child, merges, Some(InnerPlace::Loop), inner, other); }
        }
        _ => match (first_write(statement), place) {
            (Some(name), Some(place)) => {
                let held = inner.entry(name.to_owned()).or_insert(place);
                *held = place.max(*held);
            }
            _ => own_writes(statement, other),
        },
    }
}

fn all_writes(statements: &[Stmt], names: &mut Names) {
    for statement in statements {
        for child in crate::source_analysis::inplace_children(statement) { all_writes(std::slice::from_ref(child), names); }
        own_writes(statement, names);
    }
}

/// The writes of a statement and of its own bodies, without the `{ … }하고`
/// bodies in its expressions.
fn own_writes(statement: &Stmt, names: &mut Names) {
    match statement {
        Stmt::Mutate { target, .. } | Stmt::ResultFlow { destination: target, .. } => {
            if let ExprKind::Var(name) = &target.kind { names.insert(name.clone()); }
        }
        Stmt::Definition { name, .. } | Stmt::DerivedBinding { name, .. } => { names.insert(name.clone()); }
        Stmt::DeclBlock { items, .. } => names.extend(items.iter().map(|item| item.name.clone())),
        Stmt::If { then_body, else_body, .. } => {
            all_writes(&then_body.stmts, names);
            if let Some(body) = else_body { all_writes(&body.stmts, names); }
        }
        Stmt::Choose { branches, else_body, .. } => {
            for branch in branches { all_writes(&branch.body.stmts, names); }
            all_writes(&else_body.stmts, names);
        }
        _ => for body in inner_bodies(statement) { all_writes(&body.stmts, names); },
    }
}

/// How to keep a value that ended with its branch or loop.
pub(crate) fn advice(place: InnerPlace) -> &'static str {
    match place {
        InnerPlace::Loop => "되풀이 안에서 처음 담은 이름은 그 바퀴에서 끝납니다. 되풀이 밖에서 먼저 담으세요",
        InnerPlace::Sum => "`에 따라`의 갈래에서 처음 담은 이름은 그 갈래에서 끝납니다. 고름 앞에서 먼저 담으세요",
        InnerPlace::Branch =>
            "갈래 안에서 처음 담은 이름은 모든 갈래가 같은 씨로 담아야 뒤에서 쓸 수 있습니다. 갈래 앞에서 먼저 담으세요",
    }
}

/// Names that a branch or loop of the root body must not take as its own
/// first binding: lifecycle bodies and derived bindings own them.
pub(crate) fn root_world_names(program: &CanonProgram) -> Names {
    let mut world = Names::new();
    for statement in &program.root_stmts {
        if let Stmt::DerivedBinding { name, .. } = statement { world.insert(name.clone()); }
    }
    world_bodies(&program.root_stmts, &Names::new(), &mut world);
    for ddonirang_lang::TopLevelItem::SeedDef(seed) in &program.items {
        let Some(body) = &seed.body else { continue; };
        let params = seed.params.iter().map(|param| param.pin_name.clone()).collect();
        if engine_called(seed) {
            crate::source_analysis::collect_world_bindings(&body.stmts, &params, &mut world);
        }
        for statement in &body.stmts {
            if let Stmt::Hook { body, .. } = statement {
                crate::source_analysis::collect_world_bindings(&body.stmts, &params, &mut world);
            }
        }
    }
    world
}

/// The world names of every lifecycle body under these statements, at any
/// depth of the branches, loops and `{ … }하고.` around it. `held` is what
/// those bodies receive for themselves.
fn world_bodies(statements: &[Stmt], held: &Names, world: &mut Names) {
    for statement in statements {
        if world_body(statement) {
            crate::source_analysis::collect_world_bindings(std::slice::from_ref(statement), held, world);
            continue;
        }
        for (_, _, body) in crate::source_analysis::inplace_bodies(statement) { world_bodies(&body.stmts, held, world); }
        for (body, bound) in bound_bodies(statement) {
            let mut nested = held.clone();
            nested.extend(bound);
            world_bodies(&body.stmts, &nested, world);
        }
    }
}

fn engine_called(seed: &ddonirang_lang::SeedDef) -> bool {
    matches!(seed.canonical_name.as_str(), "매마디" | "매틱")
}

/// A name that a branch or loop of the root body writes first ends there, while
/// a called 움직씨 that mentions the same spelling works on a world value. The
/// two would silently be different values, so the source is refused before it
/// runs. Returns the place of the first write and the message.
pub(crate) fn called_inner_name(
    program: &CanonProgram, source: &str, declared: &std::collections::HashSet<String>,
) -> Option<(ddonirang_lang::Span, String)> {
    let inner = InnerWrites::of_root(program, declared);
    if inner.is_empty() { return None; }
    let seeds: Vec<_> = program.items.iter().map(|ddonirang_lang::TopLevelItem::SeedDef(seed)| seed).collect();
    let mentions: Vec<Mentions> = seeds.iter().map(|seed| Mentions::of_seed(seed)).collect();
    // A seed counts as called when anything that runs names it, as a call or
    // as a value that may be called later.
    let mut root = Mentions::default();
    root.body(&program.root_stmts);
    let mut pending: Vec<usize> = (0..seeds.len())
        .filter(|&index| engine_called(seeds[index]) || names_seed(&root, seeds[index])).collect();
    let mut called = BTreeSet::new();
    while let Some(index) = pending.pop() {
        if !called.insert(index) { continue; }
        pending.extend((0..seeds.len()).filter(|&next| names_seed(&mentions[index], seeds[next])));
    }
    let line = |span: ddonirang_lang::Span|
        source.get(..span.start).map_or(0, |before| before.matches('\n').count()) + 1;
    let mut pins = Names::new();
    arm_pins(&program.root_stmts, &mut pins);
    for seed in &seeds {
        if let Some(body) = &seed.body { arm_pins(&body.stmts, &mut pins); }
    }
    let mut first: Option<(ddonirang_lang::Span, String)> = None;
    for index in called {
        let seed = seeds[index];
        if !matches!(seed.seed_kind, ddonirang_lang::SeedKind::Umjikssi) { continue; }
        for (name, write) in &inner {
            let Some(mention) = mentions[index].used.get(name) else { continue; };
            if first.as_ref().is_some_and(|(held, _)| held.start <= write.start) { continue; }
            // A `채비` of a name an arm receives is refused as a captured pin:
            // the advice has to lead to a source that runs.
            let advice = if pins.contains(name) {
                format!("`{name}`은 `에 따라`의 갈래가 받는 이름이기도 하니 다른 이름으로 바꾸고, 맨 위에 `채비 {{ 새이름 := … }}.` 꼴로 먼저 만드세요")
            } else {
                format!("맨 위에 `채비 {{ {name} := … }}.` 꼴로 먼저 만드세요")
            };
            first = Some((*write, format!(
                "E_BRANCH_NAME_CALLED: 갈래나 되풀이 안에서 처음 담은 이름 `{name}`({}번째 줄)을 움직씨 `{}`({}번째 줄)도 읽거나 씁니다. \
                 안에서 담은 값과 움직씨가 다루는 값은 서로 다른 값이 됩니다. {advice}",
                line(*write), seed.canonical_name, line(*mention))));
        }
    }
    first
}

/// Every name an arm of `에 따라` receives, anywhere under these statements.
fn arm_pins(statements: &[Stmt], pins: &mut Names) {
    for statement in statements {
        for (body, bound) in bound_bodies(statement) {
            if matches!(statement, Stmt::SumMatch { .. }) { pins.extend(bound); }
            arm_pins(&body.stmts, pins);
        }
    }
}

fn names_seed(mentions: &Mentions, seed: &ddonirang_lang::SeedDef) -> bool {
    std::iter::once(&seed.canonical_name).chain(&seed.alternate_forms).any(|name| mentions.used.contains_key(name))
}

/// First writes that end with a branch or loop of the root body, in source order.
struct InnerWrites<'a> {
    merges: &'a BranchNames,
    /// Names the root body or the world already holds at this point.
    outer: Names,
    found: BTreeMap<String, ddonirang_lang::Span>,
}

impl InnerWrites<'_> {
    /// `declared` holds the names of `채비`.
    fn of_root(program: &CanonProgram, declared: &std::collections::HashSet<String>) -> BTreeMap<String, ddonirang_lang::Span> {
        let merges = BranchNames::of_root(program);
        let mut walk = InnerWrites { merges: &merges, outer: root_world_names(program), found: BTreeMap::new() };
        walk.outer.extend(declared.iter().cloned());
        for statement in &program.root_stmts {
            if let Stmt::DeclBlock { items, .. } = statement { walk.outer.extend(items.iter().map(|item| item.name.clone())); }
        }
        walk.root(&program.root_stmts);
        walk.found
    }

    /// The statements of the root body, and of each `{ … }하고.` straight in it.
    fn root(&mut self, statements: &[Stmt]) {
        let mut own = Names::new();
        for statement in statements {
            if world_body(statement) { continue; }
            for child in crate::source_analysis::inplace_children(statement) { self.root(std::slice::from_ref(child)); }
            for (body, bound) in bound_bodies(statement) { self.body(&body.stmts, 1, &bound); }
            match statement {
                Stmt::Definition { name, .. } | Stmt::DerivedBinding { name, .. } => { own.insert(name.clone()); }
                Stmt::Mutate { target, .. } | Stmt::ResultFlow { destination: target, .. } => {
                    if let ExprKind::Var(name) = &target.kind { own.insert(name.clone()); }
                }
                Stmt::If { id, .. } | Stmt::Choose { id, .. } => own.extend(self.merges.merged(*id).cloned()),
                _ => {}
            }
            self.outer.extend(std::mem::take(&mut own));
        }
    }

    /// `own` holds the names the bodies around this one bind for themselves.
    fn body(&mut self, statements: &[Stmt], depth: usize, own: &Names) {
        let mut own = own.clone();
        for statement in statements {
            if !world_body(statement) {
                for (_, _, body) in crate::source_analysis::inplace_bodies(statement) { self.body(&body.stmts, depth + 1, &own); }
            }
            match statement {
                Stmt::Definition { name, .. } | Stmt::DerivedBinding { name, .. } => { own.insert(name.clone()); }
                Stmt::DeclBlock { items, .. } => own.extend(items.iter().map(|item| item.name.clone())),
                _ if world_body(statement) => {}
                _ => {
                    if let (Some(name), Some(write), Some(span)) = (first_write(statement), write_id(statement), write_span(statement)) {
                        if !own.contains(name) && !self.outer.contains(name) && self.merges.owner_levels(write) < depth {
                            self.found.entry(name.to_owned()).or_insert(span);
                        }
                    }
                    for (body, bound) in bound_bodies(statement) {
                        let mut nested = own.clone();
                        nested.extend(bound);
                        self.body(&body.stmts, depth + 1, &nested);
                    }
                }
            }
        }
    }
}

/// Bodies whose plain writes are world values wherever they stand.
fn world_body(statement: &Stmt) -> bool {
    matches!(statement, Stmt::Hook { .. } | Stmt::HookWhenBecomes { .. } | Stmt::HookWhile { .. }
        | Stmt::Receive { .. } | Stmt::LifecycleBlock { .. } | Stmt::BeatBlock { .. })
}

fn bodies(statement: &Stmt) -> Vec<&Body> {
    match statement {
        Stmt::If { then_body, else_body, .. } => std::iter::once(then_body).chain(else_body).collect(),
        Stmt::Choose { branches, else_body, .. } => branches.iter().map(|branch| &branch.body).chain([else_body]).collect(),
        _ => inner_bodies(statement),
    }
}

/// Each inner body with the names it alone receives. An arm of `에 따라`
/// holds its own pins only: another arm's pin is no name of this body.
fn bound_bodies(statement: &Stmt) -> Vec<(&Body, Names)> {
    match statement {
        Stmt::ForEach { item, body, .. } => vec![(body, Names::from([item.clone()]))],
        Stmt::Quantifier { variable, body, .. } => vec![(body, Names::from([variable.clone()]))],
        Stmt::SumMatch { arms, default_body, .. } => arms.iter()
            .map(|arm| (&arm.body, arm.binder.iter().map(|binder| binder.pin.clone()).collect()))
            .chain(default_body.iter().map(|body| (body, Names::new())))
            .collect(),
        _ => bodies(statement).into_iter().map(|body| (body, Names::new())).collect(),
    }
}

fn write_span(statement: &Stmt) -> Option<ddonirang_lang::Span> {
    match statement {
        Stmt::Mutate { target, .. } | Stmt::ResultFlow { destination: target, .. } => Some(target.span),
        _ => None,
    }
}

/// Every name a body mentions as a value, a write target or a callee without
/// holding it itself, with the first place. A `:=` holds its name from the next
/// statement on and in the bodies inside; a loop holds its item inside the loop.
#[derive(Default)]
struct Mentions {
    used: BTreeMap<String, ddonirang_lang::Span>,
    held: Vec<Names>,
}

impl Mentions {
    fn of_seed(seed: &ddonirang_lang::SeedDef) -> Self {
        let mut found = Self::default();
        for value in seed.params.iter().filter_map(|param| param.default_value.as_ref()) { found.expr(value); }
        let params = seed.params.iter().flat_map(|param|
            std::iter::once(param.pin_name.clone()).chain(param.explicit_local_name.clone())).collect();
        if let Some(body) = &seed.body { found.inside(params, |found| found.body(&body.stmts)); }
        found
    }

    fn inside(&mut self, names: Names, visit: impl FnOnce(&mut Self)) {
        self.held.push(names);
        visit(self);
        self.held.pop();
    }

    fn hold(&mut self, name: &str) {
        if let Some(names) = self.held.last_mut() { names.insert(name.to_owned()); }
    }

    fn name(&mut self, name: &str, span: ddonirang_lang::Span) {
        if !self.held.iter().any(|names| names.contains(name)) { self.used.entry(name.to_owned()).or_insert(span); }
    }

    fn body(&mut self, statements: &[Stmt]) {
        self.inside(Names::new(), |found| for statement in statements { found.statement(statement); });
    }

    fn bodies<'a>(&mut self, bodies: impl IntoIterator<Item = &'a Body>) {
        for body in bodies { self.body(&body.stmts); }
    }

    fn statement(&mut self, statement: &Stmt) {
        match statement {
            Stmt::SumDefinition { .. } | Stmt::MetaBlock { .. } | Stmt::Pragma { .. } | Stmt::Finish { .. }
            | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
            Stmt::DeclBlock { items, .. } => for item in items {
                if let Some(value) = &item.value { self.expr(value); }
                self.hold(&item.name);
            },
            Stmt::Definition { name, value, .. } => { self.expr(value); self.hold(name); }
            Stmt::DerivedBinding { value, .. } | Stmt::Return { value, .. } => self.expr(value),
            Stmt::Mutate { target, value, .. } => { self.expr(target); self.expr(value); }
            Stmt::ResultFlow { producer, destination, .. } => { self.expr(producer); self.expr(destination); }
            Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => self.expr(expr),
            Stmt::Receive { sender, binding, condition, body, .. } => {
                if let Some(sender) = sender { self.expr(sender); }
                self.inside(binding.iter().cloned().collect(), |found| {
                    if let Some(condition) = condition { found.expr(condition); }
                    found.body(&body.stmts);
                });
            }
            Stmt::Send { sender, payload, receiver, .. } =>
                for value in sender.iter().chain([payload, receiver]) { self.expr(value); },
            Stmt::PublicObservation { fields, .. } => for field in fields { self.expr(&field.value); },
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                self.expr(subject);
                for arm in arms {
                    self.inside(arm.binder.iter().map(|binder| binder.pin.clone()).collect(), |found| found.body(&arm.body.stmts));
                }
                self.bodies(default_body);
            }
            Stmt::If { condition, then_body, else_body, .. } => {
                self.expr(condition);
                self.bodies(std::iter::once(then_body).chain(else_body));
            }
            Stmt::Choose { branches, else_body, .. } => {
                for branch in branches { self.expr(&branch.condition); self.body(&branch.body.stmts); }
                self.body(&else_body.stmts);
            }
            Stmt::Try { action: value, body, .. } | Stmt::While { condition: value, body, .. }
            | Stmt::Guard { condition: value, body, .. } | Stmt::HookWhenBecomes { condition: value, body, .. }
            | Stmt::HookWhile { condition: value, body, .. } => {
                self.expr(value);
                self.body(&body.stmts);
            }
            Stmt::ForEach { item, iterable, body, .. } => {
                self.expr(iterable);
                self.inside(Names::from([item.clone()]), |found| found.body(&body.stmts));
            }
            Stmt::Quantifier { variable, body, .. } =>
                self.inside(Names::from([variable.clone()]), |found| found.body(&body.stmts)),
            Stmt::Contract { condition, then_body, else_body, .. } => {
                self.expr(condition);
                self.bodies(then_body.iter().chain([else_body]));
            }
            Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. }
            | Stmt::LifecycleBlock { body, .. } | Stmt::Hook { body, .. } => self.body(&body.stmts),
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Var(name) => self.name(name, expr.span),
            ExprKind::Call { args, func } => {
                self.name(func, expr.span);
                for arg in args { self.expr(&arg.expr); }
            }
            ExprKind::Literal(_) | ExprKind::FlowValue | ExprKind::MathematicalSet(_) | ExprKind::Assertion(_)
            | ExprKind::StateMachine(_) | ExprKind::StateMachineSpec(_) | ExprKind::Formula(_) | ExprKind::Template(_) => {}
            ExprKind::Tensor(value) => self.expr(value.input()),
            ExprKind::MultiAxisSelection(selection) => for child in selection.children() { self.expr(child); },
            ExprKind::SumBranchValue { payload, .. } => for argument in payload { self.expr(&argument.value); },
            ExprKind::ProductConstruction { fields, .. } => for field in fields { self.expr(&field.expr); },
            ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements }
            | ExprKind::Pipe { stages: elements } => for element in elements { self.expr(element); },
            ExprKind::SelectionPlace { target: left, index: right } | ExprKind::Infix { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::FieldAccess { target: value, .. } | ExprKind::Suffix { value, .. }
            | ExprKind::Nuance { expr: value, .. } | ExprKind::Eval { thunk: value, .. } => self.expr(value),
            ExprKind::SeedLiteral { param, body } => {
                let params = param.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
                self.inside(params, |found| found.expr(body));
            }
            ExprKind::FunctionBlock { statements, result } => self.inside(Names::new(), |found| {
                for statement in &statements.stmts { found.statement(statement); }
                found.expr(result);
            }),
            ExprKind::Thunk(body) => self.body(&body.stmts),
            ExprKind::Pack { fields: values } | ExprKind::TemplateRender { inject: values, .. }
            | ExprKind::FormulaEval { inject: values, .. } => for (_, value) in values { self.expr(value); },
        }
    }
}
