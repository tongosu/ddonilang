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
    let seeds: Vec<_> = program.items.iter().map(|ddonirang_lang::TopLevelItem::SeedDef(seed)| seed).collect();
    let merges = BranchNames::of_program(program);
    let mentions: Vec<Mentions> = seeds.iter().map(|seed| Mentions::of_seed(seed, Some(&merges))).collect();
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
    let line = |span: ddonirang_lang::Span| line_note(program, source, span.start);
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
                format!("`{name}`{particle} `에 따라`의 갈래가 받는 이름이기도 하니 다른 이름으로 바꾸고, 맨 위에 `채비 {{ 새이름 := … }}.` 꼴로 먼저 만드세요",
                    particle = ddonirang_lang::name_particle(&name, "은"))
            } else {
                format!("맨 위에 `채비 {{ {name} := … }}.` 꼴로 먼저 만드세요")
            };
            first = Some((*write, format!(
                "E_BRANCH_NAME_CALLED: 갈래나 되풀이 안에서 처음 담은 이름 `{name}`{}을 움직씨 `{}`{}도 읽거나 씁니다. \
                 안에서 담은 값과 움직씨가 다루는 값은 서로 다른 값이 됩니다. {advice}",
                line(*write), seed.canonical_name, line(*mention))));
        }
    }
    first.or_else(|| unmade_name(program, source, declared, &seeds, &mentions, &root))
        .or_else(|| unmade_write(program, source, declared, &seeds))
}

/// `<-` and `->` change a name that is there already; `:=` and `채비` make
/// one (기획 새 것 137). A write to a name nothing made is refused before the
/// run, in the root body, in a hook, in a 움직씨 and in a 셈씨.
///
/// Left as it was: a name every branch of a condition writes first and the
/// body around it reads afterwards (정본 #19, still an open question), and a
/// place that is no plain name (`차림[0] <- …`, `임자.값 <- …`), which the
/// earlier checks answer.
fn unmade_write(
    program: &CanonProgram, source: &str, declared: &std::collections::HashSet<String>, seeds: &[&ddonirang_lang::SeedDef],
) -> Option<(ddonirang_lang::Span, String)> {
    let merges = BranchNames::of_program(program);
    let mut world: Names = declared.iter().cloned().collect();
    prepared_names(&program.root_stmts, &mut world);
    for seed in seeds {
        if let Some(body) = &seed.body { prepared_names(&body.stmts, &mut world); }
    }
    let mut check = WriteCheck { merges: &merges, source, found: Vec::new() };
    let mut held = world.clone();
    check.body(&program.root_stmts, &mut held, &Names::new());
    // Linking a project makes each module's root `:=` values ones its seeds read.
    let linked = seeds.iter().any(|seed| authored(&seed.canonical_name).len() != seed.canonical_name.len());
    if project_start(program).is_some() || linked { top_definitions(&program.root_stmts, &mut world); }
    for seed in seeds {
        use ddonirang_lang::SeedKind;
        match seed.seed_kind {
            SeedKind::Umjikssi | SeedKind::Semssi => {}
            // Not asked for: these keep the reading they had.
            SeedKind::Imeumssi | SeedKind::ValueFunc | SeedKind::Gallaessi | SeedKind::Relationssi | SeedKind::Sam
            | SeedKind::Heureumssi | SeedKind::Ieumssi | SeedKind::Product | SeedKind::Schema(_) | SeedKind::Named(_) => continue,
        }
        let Some(body) = &seed.body else { continue; };
        let mut held = world.clone();
        held.extend(seed.params.iter().map(|param| param.pin_name.clone()));
        // The answer of a seed is written to its own name (RD-498).
        held.insert(seed.canonical_name.clone());
        held.extend(seed.alternate_forms.iter().cloned());
        check.body(&body.stmts, &mut held, &Names::new());
    }
    check.refusal(program)
}

/// The names `채비 { … }` and `이름 = 식.` make, at any depth.
fn prepared_names(statements: &[Stmt], names: &mut Names) {
    for statement in statements {
        match statement {
            Stmt::DeclBlock { items, .. } => names.extend(items.iter().map(|item| item.name.clone())),
            Stmt::DerivedBinding { name, .. } => { names.insert(name.clone()); }
            _ => {}
        }
        for child in crate::source_analysis::inplace_children(statement) { prepared_names(std::slice::from_ref(child), names); }
        for body in bodies(statement) { prepared_names(&body.stmts, names); }
    }
}

/// The names the statements of this body make with `:=`, outside any inner body.
fn top_definitions(statements: &[Stmt], names: &mut Names) {
    for statement in statements {
        if let Stmt::Definition { name, .. } = statement { names.insert(name.clone()); }
    }
}

struct WriteCheck<'a> {
    merges: &'a BranchNames,
    source: &'a str,
    /// Every refused write: the place, the name and the note of a near name.
    found: Vec<(ddonirang_lang::Span, String, String)>,
}

impl WriteCheck<'_> {
    /// The first refused write in source order carries the place; the other
    /// names refused for the same reason are listed with it (답변 2002).
    fn refusal(mut self, program: &CanonProgram) -> Option<(ddonirang_lang::Span, String)> {
        self.found.sort_by_key(|(span, ..)| span.start);
        let (span, name, near) = self.found.first()?.clone();
        let mut others: Vec<String> = Vec::new();
        let mut seen = Names::from([name.clone()]);
        for (place, other, _) in &self.found {
            if seen.insert(other.clone()) { others.push(format!("`{other}`{}", line_note(program, self.source, place.start))); }
        }
        // With one name the text is the one it was.
        let more = match others.len() {
            0 => String::new(),
            count if count > 8 => format!(". 같은 까닭으로 막힌 이름이 더 있습니다: {} 외 {}개", others[..8].join(", "), count - 8),
            _ => format!(". 같은 까닭으로 막힌 이름이 더 있습니다: {}", others.join(", ")),
        };
        Some((span, format!(
            "E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: {name} (`<-`와 `->`는 이미 있는 이름만 바꿉니다.{near} \
             처음 만들 때는 `{name} := …`처럼 `:=`로 적으세요. 마디가 바뀌어도 이어질 값은 맨 위 `채비 {{ {name} := … }}.`에서 만드세요{more})")))
    }

    /// `held` is what exists where the body starts and grows as the body makes
    /// names. `joined` is what a condition around this body hands on (#19).
    fn body(&mut self, statements: &[Stmt], held: &mut Names, joined: &Names) {
        // A hook runs after the body around it has run: it sees every name
        // that body makes, also one made below the hook.
        let mut later = held.clone();
        top_definitions(statements, &mut later);
        for statement in statements {
            for child in crate::source_analysis::inplace_children(statement) {
                self.body(std::slice::from_ref(child), held, joined);
            }
            match statement {
                Stmt::Definition { name, .. } => { held.insert(name.clone()); }
                // A view kept with `<-` is no screen of the work and one made
                // with `:=` is: whether such a first `<-` stays is an open
                // question, so it is left as it was and the name is there after it.
                Stmt::Mutate { target, value, .. } if self.holds_view(value) => {
                    if let ExprKind::Var(name) = &target.kind { held.insert(name.clone()); }
                }
                Stmt::Mutate { target, span, .. } => self.write(target, *span, held, joined),
                Stmt::ResultFlow { destination, span, .. } => self.write(destination, *span, held, joined),
                Stmt::If { id, .. } | Stmt::Choose { id, .. } => {
                    let mut handed = joined.clone();
                    handed.extend(self.merges.merged(*id).cloned());
                    for body in bodies(statement) { self.body(&body.stmts, &mut held.clone(), &handed); }
                    held.extend(self.merges.merged(*id).cloned());
                }
                // A lap or an arm ends the names it makes.
                Stmt::ForEach { .. } | Stmt::While { .. } | Stmt::Repeat { .. } | Stmt::Quantifier { .. } | Stmt::SumMatch { .. } => {
                    for (body, bound) in bound_bodies(statement) {
                        let mut inner = held.clone();
                        inner.extend(bound);
                        self.body(&body.stmts, &mut inner, &Names::new());
                    }
                }
                Stmt::Hook { body, .. } | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. }
                | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } | Stmt::Receive { body, .. } => {
                    self.body(&body.stmts, &mut later.clone(), &Names::new());
                }
                // These run once where they stand: what they make stays.
                Stmt::Guard { .. } | Stmt::RequiredBlock { .. } | Stmt::Try { .. } | Stmt::Contract { .. } => {
                    for body in bodies(statement) { self.body(&body.stmts, held, joined); }
                }
                // No body and no write. Every statement is named on purpose.
                Stmt::DerivedBinding { .. } | Stmt::SumDefinition { .. } | Stmt::DeclBlock { .. } | Stmt::Expr { .. }
                | Stmt::Send { .. } | Stmt::Show { .. } | Stmt::Inspect { .. } | Stmt::PublicObservation { .. }
                | Stmt::MetaBlock { .. } | Stmt::Pragma { .. } | Stmt::Finish { .. } | Stmt::Return { .. }
                | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
            }
        }
    }

    fn holds_view(&self, value: &Expr) -> bool {
        self.source.get(value.span.start..value.span.end)
            .is_some_and(|text| text.contains("표준보기") || text.contains("표준보개"))
    }

    fn write(&mut self, target: &Expr, span: ddonirang_lang::Span, held: &Names, joined: &Names) {
        let ExprKind::Var(name) = &target.kind else { return; };
        if held.contains(name) || joined.contains(name) || engine_given(name) { return; }
        let _ = span;
        let near = held.iter().find(|other| near_spelling(name, other))
            .map(|other| format!(" 비슷한 이름 `{}`이(가) 있습니다.", authored(other))).unwrap_or_default();
        self.found.push((target.span, authored(name).to_owned(), near));
    }
}

/// One letter apart, counting the parts of a Hangul syllable as letters:
/// `믈` and `물`, `점수` and `점숫`. Too short a name is near everything.
fn near_spelling(left: &str, right: &str) -> bool {
    fn letters(name: &str) -> Vec<u32> {
        name.chars().flat_map(|letter| match letter as u32 {
            code @ 0xAC00..=0xD7A3 => {
                let index = code - 0xAC00;
                vec![0x1_0000 + index / 588, 0x2_0000 + index / 28 % 21, 0x3_0000 + index % 28]
            }
            code => vec![code],
        }).collect()
    }
    let (left, right) = (letters(left), letters(right));
    if left == right || left.len().min(right.len()) < 3 || left.len().abs_diff(right.len()) > 1 { return false; }
    let front = left.iter().zip(&right).take_while(|(a, b)| a == b).count();
    let back = left.iter().rev().zip(right.iter().rev()).take_while(|(a, b)| a == b).count();
    front + back + 1 >= left.len().max(right.len())
}

/// A 움직씨 that the source itself names works only on names it receives, names
/// it makes inside, and names the module makes first: `채비`, the root body,
/// lifecycle bodies, and a 움직씨 that nothing in the source names (the start
/// definition and `매마디`). A plain write to any other name would silently
/// create a world value, so the source is refused before it runs.
thread_local! {
    static PROJECT_START: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Holds the start definition a project run names while its source is read.
pub(crate) struct ProjectStart(Option<String>);

impl ProjectStart {
    /// `None` keeps what an outer caller already named.
    pub(crate) fn named(start: Option<&str>) -> Self {
        Self(PROJECT_START.with(|held| match start {
            Some(start) => held.borrow_mut().replace(start.to_owned()),
            None => held.borrow().clone(),
        }))
    }
}

impl Drop for ProjectStart {
    fn drop(&mut self) { PROJECT_START.with(|held| *held.borrow_mut() = self.0.take()); }
}

thread_local! {
    /// A start the caller of a run handed over with a linked source. Unlike the
    /// start a linker checked, nothing has yet seen that the source defines it.
    static HANDED_START: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Holds the start a run was handed with its source, while that source is read.
/// The engine that runs a linked source need not be the one that linked it, so
/// the workbench says which 움직씨 starts the project. A name the source does
/// not define as a 움직씨 counts for nothing: the source is read as a single one.
pub(crate) struct HandedStart(Option<String>);

impl HandedStart {
    pub(crate) fn named(start: &str) -> Self {
        Self(HANDED_START.with(|held| held.borrow_mut().replace(start.to_owned())))
    }
}

impl Drop for HandedStart {
    fn drop(&mut self) { HANDED_START.with(|held| *held.borrow_mut() = self.0.take()); }
}

thread_local! {
    /// The linked source last handed out for a run, with its start: a caller
    /// that parses that source without naming the start is answered from here.
    static LINKED_START: std::cell::RefCell<Option<(String, String, String)>> = const { std::cell::RefCell::new(None) };
}

/// Notes the start of a linked source where the source is made, so every way
/// of parsing it knows which 움직씨 the project starts.
pub(crate) fn remember_linked_start(path: &str, source: &str, start: Option<&str>) {
    LINKED_START.with(|held| *held.borrow_mut() = start.map(|start| (path.to_owned(), source.to_owned(), start.to_owned())));
}

/// The start of the project this program was linked from, if it is one.
/// Collect the same authored world places used by the name checks. A seed
/// which happens to have no callers is not an implicit project start.
pub(crate) fn new_world_names(program: &CanonProgram) -> Vec<String> {
    let mut names = root_world_names(program);
    names.extend(crate::ddn_runtime::authored_top_level_decl_names(program, &program.origin.source));
    if let Some(start) = project_start(program) {
        for ddonirang_lang::TopLevelItem::SeedDef(seed) in &program.items {
            if seed.canonical_name != start { continue; }
            if let Some(body) = &seed.body {
                let params = seed.params.iter().map(|param| param.pin_name.clone()).collect();
                crate::source_analysis::collect_world_bindings(&body.stmts, &params, &mut names);
                arm_bindings(&body.stmts, &params, &mut names);
            }
        }
    }
    names.into_iter().filter(|name| !name.starts_with("__ddn_")).collect()
}

fn project_start(program: &CanonProgram) -> Option<String> {
    let handed = HANDED_START.with(|start| start.borrow().clone()).filter(|start| program.items.iter().any(
        |ddonirang_lang::TopLevelItem::SeedDef(seed)| seed.canonical_name == *start
            && matches!(seed.seed_kind, ddonirang_lang::SeedKind::Umjikssi)));
    if handed.is_some() { return handed; }
    PROJECT_START.with(|start| start.borrow().clone()).or_else(|| LINKED_START.with(|held| {
        held.borrow().as_ref().filter(|(path, linked, _)|
            *path == program.origin.file_path && *linked == program.origin.source).map(|(_, _, start)| start.clone())
    }))
}

/// `(3번째 줄)` for a single source. A linked project counts lines over all
/// its modules at once, which is no line of any file: there the place is left
/// to the span the rejection carries. Other checks of names use this too.
pub(crate) fn line_note(program: &CanonProgram, source: &str, offset: usize) -> String {
    if project_start(program).is_some() { return String::new(); }
    format!("({}번째 줄)", source.get(..offset).map_or(0, |before| before.matches('\n').count()) + 1)
}

fn unmade_name(
    program: &CanonProgram, source: &str, declared: &std::collections::HashSet<String>,
    seeds: &[&ddonirang_lang::SeedDef], mentions: &[Mentions], root: &Mentions,
) -> Option<(ddonirang_lang::Span, String)> {
    // Only the start the project names makes world values of its own. Without
    // one, a linked project is read as before: any 움직씨 nothing names may be it.
    let start = project_start(program);
    let linked = seeds.iter().any(|seed| authored(&seed.canonical_name).len() != seed.canonical_name.len());
    let makes = |seed: &ddonirang_lang::SeedDef| match &start {
        Some(start) => seed.canonical_name == *start,
        None => linked && !engine_called(seed)
            && !(names_seed(root, seed) || mentions.iter().any(|other| names_seed(other, seed))),
    };
    let mut made = root_world_names(program);
    made.extend(declared.iter().cloned());
    // A root `:=` stays with the root body: no seed reads or changes it.
    crate::source_analysis::collect_world_bindings(&program.root_stmts, &Default::default(), &mut made);
    // The shared collector does not read the arms of `에 따라`; a start or a
    // hook makes a world name there as it does in any other branch.
    for statement in &program.root_stmts {
        if matches!(statement, Stmt::Hook { .. } | Stmt::HookWhenBecomes { .. } | Stmt::HookWhile { .. }
            | Stmt::Receive { .. } | Stmt::LifecycleBlock { .. } | Stmt::BeatBlock { .. }) {
            arm_bindings(std::slice::from_ref(statement), &Names::new(), &mut made);
        }
    }
    for seed in seeds {
        let Some(body) = &seed.body else { continue; };
        let params: Names = seed.params.iter().map(|param| param.pin_name.clone()).collect();
        if engine_called(seed) || makes(seed) { arm_bindings(&body.stmts, &params, &mut made); }
        for statement in &body.stmts {
            if matches!(statement, Stmt::Hook { .. }) { arm_bindings(std::slice::from_ref(statement), &params, &mut made); }
        }
    }
    let mut written = made.clone();
    all_writes(&program.root_stmts, &mut written);
    // A project is another matter: linking makes each module's root `:=`
    // values ones its seeds read.
    if start.is_some() { made.extend(written.iter().cloned()); }
    for seed in seeds {
        let Some(body) = &seed.body else { continue; };
        // A value function's local definitions cannot shadow a builtin in
        // another seed. World bindings and root writes are collected above.
        if !matches!(seed.seed_kind, ddonirang_lang::SeedKind::Semssi | ddonirang_lang::SeedKind::ValueFunc) {
            all_writes(&body.stmts, &mut written);
        }
        if makes(seed) {
            let params = seed.params.iter().map(|param| param.pin_name.clone()).collect();
            crate::source_analysis::collect_world_bindings(&body.stmts, &params, &mut made);
        }
    }
    let seed_names: Names = seeds.iter()
        .flat_map(|seed| std::iter::once(&seed.canonical_name).chain(&seed.alternate_forms)).cloned().collect();
    let line = |span: ddonirang_lang::Span| line_note(program, source, span.start);
    // Name resolution leaves some bodies unread (a `에 대해` body is one). A
    // value read there has no fact at all; a known name read elsewhere has one.
    let facts = program.origin.name_resolution()?;
    let mut unknown = std::collections::HashSet::new();
    let mut resolved = std::collections::HashSet::new();
    for usage in facts.uses() {
        use ddonirang_lang::name_resolution::{BindingState, Issue};
        match usage.state() {
            BindingState::Unresolved(Issue::UnknownName) => { unknown.insert(usage.name_span().start); }
            // The mark of a body left unread says nothing about the name.
            BindingState::Unresolved(Issue::OwnerSpecificScope) => {}
            _ => { resolved.insert(usage.name_span().start); }
        }
    }
    // Where name resolution was asked about a name: a call's own name, when
    // the place is a call's. A call the parser binds itself (`가리키기`, `읽기`)
    // keeps no place for its name, and nothing was asked about it.
    let asked = |found: &Mentions, name: &String, place: &ddonirang_lang::Span| match found.calls.get(&(name.clone(), place.start)) {
        Some(call) => program.origin.authored_call_name_span(*call).map(|written| written.start),
        None => Some(place.start),
    };
    let mut first: Option<(ddonirang_lang::Span, String)> = None;
    for (seed, found) in seeds.iter().zip(mentions) {
        if !matches!(seed.seed_kind, ddonirang_lang::SeedKind::Umjikssi) || engine_called(seed) { continue; }
        for (name, place) in &found.unjoined {
            if made.contains(name) || seed_names.contains(name) { continue; }
            // A name no write gives a value is the source's only where name
            // resolution found nothing behind it and the engine does not answer
            // it either: reading such a name stops the run.
            let at = asked(found, name, place);
            if !written.contains(name) && (engine_given(name) || !at.is_some_and(|at| unknown.contains(&at)
                || (found.read.contains(name) && !resolved.contains(&at)))) { continue; }
            if first.as_ref().is_some_and(|(held, _)| held.start <= place.start) { continue; }
            let name = authored(name);
            first = Some((*place, format!(
                "E_SEED_NAME_UNMADE: 움직씨 `{}`이(가) 쓰는 이름 `{name}`{}은 받은 이름도, 안에서 만든 이름도, 먼저 만든 이름도 아닙니다. \
                 맨 위에 `채비 {{ {name} := … }}.` 꼴로 먼저 만들거나 받는자리로 받으세요",
                authored(&seed.canonical_name), line(*place))));
        }
    }
    // A hook or a `에 대해` loop of the root body is read the same way: a name
    // nothing gives a value is unknown there too, and saying so here keeps a
    // later check from answering with what it could not derive from the name.
    let mut hooks = Mentions::default();
    hook_mentions(&program.root_stmts, &Names::new(), &mut hooks);
    for (name, place) in &hooks.used {
        if written.contains(name) || seed_names.contains(name) || engine_given(name) { continue; }
        let at = asked(&hooks, name, place);
        if !at.is_some_and(|at| unknown.contains(&at) || (hooks.read.contains(name) && !resolved.contains(&at))) { continue; }
        if first.as_ref().is_some_and(|(held, _)| held.start <= place.start) { continue; }
        first = Some((*place, format!("E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: {} (먼저 이름에 값을 담거나 이름을 확인하세요.)", authored(name))));
    }
    first
}

/// What the hooks and `에 대해` loops under these statements mention, at any
/// depth of the branches around them. `held` is what those branches receive.
fn hook_mentions(statements: &[Stmt], held: &Names, found: &mut Mentions) {
    for statement in statements {
        if matches!(statement, Stmt::Hook { .. } | Stmt::HookWhenBecomes { .. } | Stmt::HookWhile { .. }
            | Stmt::BeatBlock { .. } | Stmt::ForEach { .. }) {
            found.inside(held.clone(), |found| found.statement(statement));
            continue;
        }
        for (body, bound) in bound_bodies(statement) {
            let mut nested = held.clone();
            nested.extend(bound);
            hook_mentions(&body.stmts, &nested, found);
        }
    }
}

/// The world names the arms of `에 따라` under these statements write, at any
/// depth. `held` is what the bodies around an arm receive.
fn arm_bindings(statements: &[Stmt], held: &Names, names: &mut Names) {
    for statement in statements {
        for (body, bound) in bound_bodies(statement) {
            let mut nested = held.clone();
            nested.extend(bound);
            if matches!(statement, Stmt::SumMatch { .. }) {
                crate::source_analysis::collect_world_bindings(&body.stmts, &nested, names);
            }
            arm_bindings(&body.stmts, &nested, names);
        }
    }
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

/// Names the engine answers although name resolution finds no definition:
/// the three words of every program and host values such as `샘.키보드.…`.
fn engine_given(name: &str) -> bool {
    name.contains('.') || matches!(name, "참" | "거짓" | "없음" | "입력키" | "프레임수")
}

/// The spelling the author wrote. Linking a project puts `__ddn_mod_<24 hex>_`
/// before every name of a module (`local_project::project_linking`).
fn authored(name: &str) -> &str {
    name.strip_prefix("__ddn_mod_")
        .and_then(|rest| rest.get(24..).filter(|_| rest.bytes().take(24).all(|byte| byte.is_ascii_hexdigit())))
        .and_then(|rest| rest.strip_prefix('_'))
        .unwrap_or(name)
}

fn names_seed(mentions: &Mentions, seed: &ddonirang_lang::SeedDef) -> bool {
    std::iter::once(&seed.canonical_name).chain(&seed.alternate_forms).any(|name| mentions.used.contains_key(name) || mentions.orders.contains(name))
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

/// The kinds of the literals written to `name` under this statement. A value
/// that is no literal says nothing here.
fn written_kinds(statement: &Stmt, name: &str, kinds: &mut BTreeSet<u8>) {
    use ddonirang_lang::Literal;
    let (target, value) = match statement {
        Stmt::Mutate { target, value, .. } => (target, value),
        Stmt::ResultFlow { producer, destination, .. } => (destination, producer),
        _ => {
            for body in bodies(statement) {
                for inner in &body.stmts { written_kinds(inner, name, kinds); }
            }
            return;
        }
    };
    if !matches!(&target.kind, ExprKind::Var(written) if written == name) { return; }
    // `참` and `거짓` are read as names the engine answers.
    if let ExprKind::Var(word) = &value.kind {
        match word.as_str() {
            "참" | "거짓" => { kinds.insert(2); }
            "없음" => { kinds.insert(6); }
            _ => {}
        }
    }
    if let ExprKind::Literal(literal) = &value.kind {
        kinds.insert(match literal {
            // Numbers of different kinds are left to the numeric check.
            Literal::Int(_) | Literal::Fixed64(_) | Literal::Binary64 { .. } | Literal::ExactDecimal { .. }
            | Literal::ExactInteger { .. } => 0,
            Literal::String(_) => 1,
            Literal::Bytes(_) => 7,
            Literal::Bool(_) => 2,
            Literal::Atom(_) => 3,
            Literal::Regex(_) => 4,
            Literal::Resource(_) => 5,
            Literal::None => 6,
        });
    }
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
        Stmt::Try { body, mode: ddonirang_lang::TryMode::Recovery { cause_span: Some(_) }, .. } =>
            vec![(body, Names::from(["까닭".to_owned()]))],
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
struct Mentions<'m> {
    // The card walk distinguishes a plain destination from a value read.
    card: bool,
    incomplete: bool,
    /// The joins of the body read, when it is a seed's: a name every normal
    /// branch of a condition writes first is made there (#19, 답변 2002).
    merges: Option<&'m BranchNames>,
    /// What the conditions passed so far in this body have made that way.
    joined: Names,
    /// `used` without the mentions a join answers, in the branches and after.
    unjoined: BTreeMap<String, ddonirang_lang::Span>,
    used: BTreeMap<String, ddonirang_lang::Span>,
    /// The names of `used` that some place reads as a value, not only calls.
    read: Names,
    /// `작은순` and `큰순` written as the order of a sort. They need no maker,
    /// but a definition of that name counts as named.
    orders: Names,
    /// The calls behind the places above, by name and where the call begins. A
    /// call begins where its first argument does, so its name is asked about
    /// where the author wrote the name, not where the call begins.
    calls: BTreeMap<(String, usize), NodeId>,
    held: Vec<Names>,
}

impl<'m> Mentions<'m> {
    fn of_seed(seed: &ddonirang_lang::SeedDef, merges: Option<&'m BranchNames>) -> Self {
        let mut found = Self { merges, ..Self::default() };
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
        if self.held.iter().any(|names| names.contains(name)) { return; }
        self.used.entry(name.to_owned()).or_insert(span);
        if !self.joined.contains(name) { self.unjoined.entry(name.to_owned()).or_insert(span); }
    }

    fn body(&mut self, statements: &[Stmt]) {
        // What a condition joins is there until the body around it ends.
        let before = self.joined.clone();
        self.inside(Names::new(), |found| for statement in statements { found.statement(statement); });
        self.joined = before;
    }

    /// Branches that write plainly different kinds make no one name, as in
    /// the root body: the name stays unmade after the condition.
    fn join(&mut self, condition: NodeId, statement: &Stmt) {
        let Some(merges) = self.merges else { return; };
        for name in merges.merged(condition) {
            let mut kinds = BTreeSet::new();
            written_kinds(statement, name, &mut kinds);
            if kinds.len() <= 1 { self.joined.insert(name.clone()); }
        }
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
            Stmt::Mutate { target, value, .. } => {
                if !self.card || !matches!(&target.kind, ExprKind::Var(_)) { self.expr(target); }
                self.expr(value);
            }
            Stmt::ResultFlow { producer, destination, .. } => {
                self.expr(producer);
                if !self.card || !matches!(&destination.kind, ExprKind::Var(_)) { self.expr(destination); }
            }
            Stmt::Expr { expr, .. } if expr.is_work_end_request() => {}
            Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => self.expr(expr),
            Stmt::Receive { sender, binding, condition, body, .. } => {
                if let Some(sender) = sender { self.party(sender); }
                self.inside(binding.iter().cloned().collect(), |found| {
                    if let Some(condition) = condition { found.expr(condition); }
                    found.body(&body.stmts);
                });
            }
            Stmt::Send { sender, payload, receiver, .. } => {
                for party in sender.iter().chain([receiver]) { self.party(party); }
                self.expr(payload);
            }
            Stmt::PublicObservation { fields, .. } => for field in fields { self.expr(&field.value); },
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                self.expr(subject);
                for arm in arms {
                    self.inside(arm.binder.iter().map(|binder| binder.pin.clone()).collect(), |found| found.body(&arm.body.stmts));
                }
                self.bodies(default_body);
            }
            Stmt::If { id, condition, then_body, else_body, .. } => {
                self.expr(condition);
                self.join(*id, statement);
                self.bodies(std::iter::once(then_body).chain(else_body));
            }
            Stmt::Choose { id, branches, else_body, .. } => {
                // A condition is read before any branch has written.
                let before = self.joined.clone();
                self.join(*id, statement);
                let after = std::mem::replace(&mut self.joined, before.clone());
                for branch in branches {
                    self.joined = before.clone();
                    self.expr(&branch.condition);
                    self.joined = after.clone();
                    self.body(&branch.body.stmts);
                }
                self.joined = after;
                self.body(&else_body.stmts);
            }
            Stmt::Try { action, mode: ddonirang_lang::TryMode::Recovery { cause_span: Some(_) }, body, .. } => {
                self.expr(action);
                self.inside(Names::from(["까닭".to_owned()]), |found| found.body(&body.stmts));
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

    /// Who sends or receives is named, not read as a value.
    fn party(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Var(name) => self.name(name, expr.span),
            _ => self.expr(expr),
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Var(name) => {
                if !self.held.iter().any(|names| names.contains(name)) && !(self.card && self.joined.contains(name)) {
                    self.read.insert(name.clone());
                }
                self.name(name, expr.span);
            }
            ExprKind::Call { args, func } => {
                if self.card && self.held.iter().any(|names| names.contains(func)) { self.incomplete = true; }
                self.calls.entry((func.clone(), expr.span.start)).or_insert(expr.id);
                self.name(func, expr.span);
                let reads_kind = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func) == ddonirang_lang::stdlib::builtin_registry::제이슨_읽기;
                let order = crate::function_call_graph::written_sort_order(func, args).map(|(slot, _)| slot);
                for (index, arg) in args.iter().enumerate() {
                    if let (true, ExprKind::Var(name)) = (order == Some(index), &arg.expr.kind) {
                        self.orders.insert(name.clone());
                        continue;
                    }
                    // The kind handed to `제이슨.읽기` is the name of a kind, not of
                    // a value; the root check leaves it to the reader as well.
                    if reads_kind && matches!(&arg.expr.kind, ExprKind::Var(_))
                        && ddonirang_lang::stdlib::json_read_argument_pin(arg) == Some("씨") { continue; }
                    self.expr(&arg.expr);
                }
            }
            ExprKind::Literal(_) | ExprKind::FlowValue => {}
            ExprKind::MathematicalSet(_) | ExprKind::Assertion(_) | ExprKind::StateMachine(_)
            | ExprKind::StateMachineSpec(_) | ExprKind::Formula(_) | ExprKind::Template(_) => {
                self.incomplete = true;
            }
            ExprKind::Tensor(value) => self.expr(value.input()),
            ExprKind::MultiAxisSelection(selection) => for child in selection.children() { self.expr(child); },
            ExprKind::SumBranchValue { payload, .. } => for argument in payload { self.expr(&argument.value); },
            ExprKind::ProductConstruction { fields, .. } => for field in fields { self.expr(&field.expr); },
            ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements }
            | ExprKind::Pipe { stages: elements } => for element in elements { self.expr(element); },
            ExprKind::Choice { condition, then_value, else_value } => { self.expr(condition); self.expr(then_value); self.expr(else_value); }
            ExprKind::SelectionPlace { target: left, index: right } | ExprKind::Infix { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::FieldAccess { target: value, .. } | ExprKind::Suffix { value, .. }
            | ExprKind::Nuance { expr: value, .. } | ExprKind::Eval { thunk: value, .. } => self.expr(value),
            ExprKind::SeedLiteral { param, body } => {
                self.incomplete = true;
                let params = param.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
                self.inside(params, |found| found.expr(body));
            }
            ExprKind::FunctionBlock { statements, result } => {
                self.incomplete = true;
                let before = self.joined.clone();
                self.inside(Names::new(), |found| {
                    for statement in &statements.stmts { found.statement(statement); }
                    found.expr(result);
                });
                self.joined = before;
            }
            ExprKind::Thunk(body) => {
                self.incomplete = true;
                self.body(&body.stmts);
            }
            ExprKind::Pack { fields: values } | ExprKind::TemplateRender { inject: values, .. }
            | ExprKind::FormulaEval { inject: values, .. } => for (_, value) in values { self.expr(value); },
        }
    }
}

/// A write's root name: `물 <- …`, `물[1] <- …` and `물.칸 <- …` all rebind `물`.
fn written_root(mut target: &Expr) -> Option<(&str, ddonirang_lang::Span)> {
    loop {
        match &target.kind {
            ExprKind::Var(name) => return Some((name, target.span)),
            ExprKind::FieldAccess { target: inner, .. } | ExprKind::SelectionPlace { target: inner, .. } => target = inner,
            ExprKind::MultiAxisSelection(selection) => target = &selection.target,
            _ => return None,
        }
    }
}

/// Every world name something rebinds after it was made, with the first place.
/// Making a name (`채비`, `:=`) is no rebinding; a name a body holds itself is
/// no world name. An `<<-` name follows what it reads, so it counts as rebound.
fn rebound_names(statements: &[Stmt], held: &Names, top: bool, found: &mut BTreeMap<String, ddonirang_lang::Span>) {
    let mut held = held.clone();
    for statement in statements {
        match statement {
            Stmt::Definition { name, .. } if !top => { held.insert(name.clone()); }
            Stmt::DeclBlock { items, .. } if !top => held.extend(items.iter().map(|item| item.name.clone())),
            Stmt::DerivedBinding { name, span, .. } => { found.entry(name.clone()).or_insert(*span); }
            Stmt::Mutate { target, .. } | Stmt::ResultFlow { destination: target, .. } => {
                if let Some((name, span)) = written_root(target) {
                    if !held.contains(name) { found.entry(name.to_owned()).or_insert(span); }
                }
            }
            _ => {}
        }
        for (body, bound) in bound_bodies(statement) {
            let inner = held.union(&bound).cloned().collect();
            rebound_names(&body.stmts, &inner, false, found);
        }
    }
}

/// Direct effects use the same lexical walk and rebound roots as the changing-read check.
/// A single spelling with several potential owners is not evidence of a selected overload.
pub(crate) fn word_access(program: &CanonProgram) -> BTreeMap<NodeId, crate::source_analysis::WordAccess> {
    use crate::source_analysis::{AccessName, AccessSide, WordAccess};
    use ddonirang_lang::{SeedKind, TopLevelItem};
    let seeds: Vec<_> = program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed).collect();
    let mut owners: BTreeMap<String, Option<usize>> = BTreeMap::new();
    for (i, seed) in seeds.iter().enumerate() {
        for surface in seed.callable_surface_names() {
            owners.entry(surface).and_modify(|owner| *owner = None).or_insert(Some(i));
        }
    }
    let mut world: Names = new_world_names(program).into_iter().collect();
    let mut root_changes = BTreeMap::new();
    rebound_names(&program.root_stmts, &Names::new(), true, &mut root_changes);
    world.extend(root_changes.into_keys());
    let merges = BranchNames::of_program(program);
    let mut direct = Vec::with_capacity(seeds.len());
    for seed in &seeds {
        let mut held: Names = seed.params.iter().flat_map(|param|
            std::iter::once(param.pin_name.clone()).chain(param.explicit_local_name.clone())).collect();
        held.insert(seed.canonical_name.clone());
        held.extend(seed.alternate_forms.iter().cloned());
        let mut found = Mentions { merges: Some(&merges), card: true, ..Mentions::default() };
        for value in seed.params.iter().filter_map(|param| param.default_value.as_ref()) {
            found.expr(value);
        }
        let mut changes = BTreeMap::new();
        if let Some(body) = &seed.body {
            found.inside(held.clone(), |walk| walk.body(&body.stmts));
            rebound_names(&body.stmts, &held, false, &mut changes);
        } else {
            found.incomplete = true;
        }
        let mut calls = BTreeSet::new();
        for (name, _) in found.calls.keys() {
            if let Some(Some(index)) = owners.get(name) {
                calls.insert(*index);
            } else {
                found.incomplete = true;
            }
        }
        let writes: Names = changes.into_keys().filter(|name| !held.contains(name)).collect();
        let known = !found.incomplete && found.orders.is_empty()
            && found.read.iter().all(|name| world.contains(name) || matches!(name.as_str(), "참" | "거짓" | "없음"))
            && writes.is_subset(&world);
        let reads: Names = found.read.intersection(&world).cloned().collect();
        direct.push((known, reads, writes, calls));
    }
    let mut words = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        if !matches!(seed.seed_kind, SeedKind::Semssi | SeedKind::Umjikssi) || engine_called(seed) { continue; }
        let Some(authored) = program.origin.source.get(seed.span.start..seed.span.end) else { continue; };
        if !authored.contains(seed.canonical_name.as_str()) { continue; }
        let prefix = &program.origin.source[..seed.span.start];
        let mut pending = std::collections::VecDeque::from([(index, None::<String>)]);
        let mut seen = BTreeSet::new();
        let mut known = true;
        let mut reads = BTreeMap::new();
        let mut writes = BTreeMap::new();
        while let Some((current, through)) = pending.pop_front() {
            if !seen.insert(current) { continue; }
            let (complete, inputs, outputs, calls) = &direct[current];
            known &= *complete;
            for name in inputs { reads.entry(name.clone()).or_insert_with(|| through.clone()); }
            for name in outputs { writes.entry(name.clone()).or_insert_with(|| through.clone()); }
            for &next in calls {
                pending.push_back((next, through.clone().or_else(|| Some(seeds[next].canonical_name.clone()))));
            }
        }
        let side = |names: BTreeMap<String, Option<String>>| AccessSide {
            known,
            status: (!known).then_some("모름"),
            names: if known { names.into_iter().map(|(name, through)| AccessName { name, through }).collect() }
                else { Vec::new() },
        };
        words.insert(seed.id, WordAccess {
            name: seed.canonical_name.clone(),
            line: prefix.matches('\n').count() + 1,
            column: prefix.rsplit('\n').next().unwrap_or_default().chars().count() + 1,
            reads: side(reads),
            writes: side(writes),
        });
    }
    words
}

/// 한 줄 셈씨(`이름 (… --> …) := 식.`, RD-406) answers from what it receives and
/// from names nothing rebinds. Reading a name that changes would make the same
/// call give different answers, so the source is refused before it runs.
/// Returns the place of the read and the message.
pub(crate) fn single_expression_changing_read(program: &CanonProgram, source: &str) -> Option<(ddonirang_lang::Span, String)> {
    let seeds: Vec<_> = program.items.iter().map(|ddonirang_lang::TopLevelItem::SeedDef(seed)| seed).collect();
    let single: Vec<_> = seeds.iter().filter(|seed| seed.result_type.is_some() && seed.proof_header.is_none()
        && matches!(seed.seed_kind, ddonirang_lang::SeedKind::ValueFunc)).collect();
    if single.is_empty() { return None; }
    let mut rebound = BTreeMap::new();
    rebound_names(&program.root_stmts, &Names::new(), true, &mut rebound);
    for seed in &seeds {
        let Some(body) = &seed.body else { continue; };
        let params = seed.params.iter().flat_map(|param|
            std::iter::once(param.pin_name.clone()).chain(param.explicit_local_name.clone()))
            .chain(std::iter::once(seed.canonical_name.clone())).collect();
        rebound_names(&body.stmts, &params, false, &mut rebound);
    }
    if rebound.is_empty() { return None; }
    // A linked project has no single line count, so the note is empty there.
    let line = |span: ddonirang_lang::Span| line_note(program, source, span.start);
    let mut first: Option<(ddonirang_lang::Span, String)> = None;
    for seed in single {
        let mentions = Mentions::of_seed(seed, None);
        for (name, read) in &mentions.used {
            let Some(write) = rebound.get(name) else { continue; };
            if first.as_ref().is_some_and(|(held, _)| held.start <= read.start) { continue; }
            first = Some((*read, format!(
                "E_SINGLE_EXPRESSION_CHANGING_READ: 한 줄 셈씨 `{}` 안의 이름 `{name}`{}은 다른 곳{}에서 바뀌는 값입니다. \
                 한 줄 셈씨는 받은 값과 바뀌지 않는 값으로만 셈합니다. `{name}`을(를) 받는자리로 받거나, \
                 세계를 살피는 셈이면 `(…) {}:씨:셈씨 := {{ … }}.` 꼴로 적으세요",
                seed.canonical_name, line(*read), line(*write), seed.canonical_name)));
        }
    }
    first
}

#[cfg(test)]
mod single_expression_tests {
    use crate::ddn_runtime::DdnProgram;

    fn refused(source: &str) -> Option<String> {
        DdnProgram::from_v25_source(source, "한줄.ddn").err()
    }

    #[test]
    fn a_single_expression_function_reads_what_it_receives_and_what_never_changes() {
        for source in [
            "잔량 (전체:바른수 --> 바른수) := 전체 - 1.\n(9) 잔량 보여주기.",
            "채비 { 물 := 9. }.\n잔량 (양:바른수 --> 바른수) := 물 - 양.\n(1) 잔량 보여주기.",
            "채비 { 물 := 9. 남은 := 0. }.\n잔량 (물:바른수 --> 바른수) := 물 - 1.\n(매마디)마다 { 물 <- 물 - 1. 남은 <- (물) 잔량. }.",
        ] {
            assert_eq!(refused(source), None, "{source}");
        }
    }

    #[test]
    fn a_single_expression_function_does_not_read_a_name_that_changes() {
        for (source, name) in [
            ("채비 { 물 := 9. }.\n잔량 (양:바른수 --> 바른수) := 물 - 양.\n(1) 잔량 보여주기.\n물 <- 5.\n(1) 잔량 보여주기.", "물"),
            ("채비 { 물 := 9. }.\n잔량 (양:바른수 --> 바른수) := 물 - 양.\n(매마디)마다 { 물 <- 물 - 1. (1) 잔량 보여주기. }.", "물"),
            ("채비 { 물 := 9. 용량:바른수. }.\n용량 <<- 물 - 1.\n잔량 (양:바른수 --> 바른수) := 용량 - 양.\n(매마디)마다 { 물 <- 물 - 1. }.", "용량"),
        ] {
            let message = refused(source).unwrap_or_else(|| panic!("거부되지 않았다: {source}"));
            assert!(message.contains("E_SINGLE_EXPRESSION_CHANGING_READ") && message.contains(&format!("이름 `{name}`")), "{message}");
        }
    }
}
