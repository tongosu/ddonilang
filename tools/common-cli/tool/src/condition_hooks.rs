//! `(조건)이 될때`, which compares the end of one madi with the end of the last.
//!
//! The hook does its work at the end of a madi in which its condition is true
//! and was false at the end of the madi before. It is rewritten into ordinary
//! statements, so pausing, saving, replaying and work limits need no rule of
//! their own. What the last madi saw is an ordinary world value, saved with it.
//!
//! - All conditions are sampled before any hook works, so one hook cannot wake
//!   another in the same madi.
//! - A condition counts as "was true" only when it is true both at the sample
//!   and after the work. A hook that undoes its own condition can work again,
//!   and a condition made true by a later hook is not missed.
//! - Hooks that work in the same madi do so in source order. Two of them may
//!   not write the same world name: that madi is refused as a whole.
//! - Each work is a hook of its own, and no word leaves it early. `마침.` in a
//!   움직씨 it calls leaves only that 움직씨; the work goes on after the call.
//!   What the madi saw is stored just before the work, so it does not work again.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::ddn_runtime::{nested_bodies, read_names, source_calls, target_root};
use ddonirang_lang::ast::{Body, CanonProgram, DeclItem, DeclKind, HookKind, Literal, Mood, NodeId, SeedKind, TypeRef};
use ddonirang_lang::{Expr, ExprKind, Span, Stmt, TopLevelItem};

/// `#` cannot be written in a source name, so no work can own these names.
const BEFORE: &str = "될때앞#";
const NOW: &str = "될때지금#";

/// Parsed ids are small and dense; the rewritten nodes stay apart from them.
const FIRST_ID: NodeId = 1 << 40;

/// Hooks from here on run between the sample and the last look. Derived names
/// do not settle before them: a work reads what the sample read.
const FIRST_QUIET_ID: NodeId = 1 << 41;

/// Whether the engine wrote this hook.
pub(crate) fn is_rewritten(id: NodeId) -> bool { id > FIRST_ID }

/// Whether derived names settle before this hook.
pub(crate) fn settles_first(id: NodeId) -> bool { id > FIRST_ID && id < FIRST_QUIET_ID }

/// Whether this hook shares its sample with the ones after it. Messages wait
/// for the whole group, so that no work sees what a receiver changed.
pub(crate) fn shares_sample(id: NodeId) -> bool { id > FIRST_QUIET_ID }

/// The part that must follow everything else in the madi, an explicit start included.
pub(crate) fn ends_madi(stmt: &Stmt) -> bool {
    matches!(stmt, Stmt::Hook { id, kind: HookKind::EveryMadi, .. } if is_rewritten(*id))
}

struct Hook { span: Span, condition: Expr, body: Body }

/// `keys` holds what tells the hooks apart in the saved world.
struct Nodes { last: NodeId, quiet: NodeId, keys: Vec<String> }

impl Nodes {
    fn next(&mut self) -> NodeId { self.last += 1; self.last }

    fn expr(&mut self, span: Span, kind: ExprKind) -> Expr { Expr::new(self.next(), span, kind) }

    fn name(&mut self, span: Span, prefix: &str, order: usize) -> Expr {
        self.expr(span, ExprKind::Var(format!("{prefix}{}", self.keys[order])))
    }

    fn truth(&mut self, span: Span, value: bool) -> Expr { self.expr(span, ExprKind::Literal(Literal::Bool(value))) }

    fn body(&mut self, span: Span, stmts: Vec<Stmt>) -> Body { Body { id: self.next(), span, stmts } }

    fn write(&mut self, span: Span, target: Expr, value: Expr) -> Stmt {
        Stmt::Mutate {
            id: self.next(), span, mood: Mood::Declarative, target, value,
            deferred: false, deferred_span: None, keep_on_failure: None, right_arrow: false,
        }
    }

    fn root_hook(&mut self, span: Span, kind: HookKind, stmts: Vec<Stmt>) -> Stmt {
        let body = self.body(span, stmts);
        Stmt::Hook { id: self.next(), span, mood: Mood::Declarative, kind, body }
    }

    fn quiet_hook(&mut self, span: Span, stmts: Vec<Stmt>) -> Stmt {
        let body = self.body(span, stmts);
        self.quiet += 1;
        Stmt::Hook { id: self.quiet, span, mood: Mood::Declarative, kind: HookKind::EveryMadi, body }
    }

    fn when(&mut self, span: Span, condition: Expr, then_body: Body) -> Stmt {
        Stmt::If { id: self.next(), span, mood: Mood::Declarative, condition, then_body, else_body: None, else_is_chain: false }
    }

    /// True now and false at the end of the last madi.
    fn if_due_body(&mut self, span: Span, at: Span, order: usize, body: Body) -> Stmt {
        let (left, right) = (self.name(at, BEFORE, order), self.truth(at, false));
        let was_false = self.expr(at, ExprKind::Infix { left: Box::new(left), op: "==".to_owned(), right: Box::new(right) });
        let work = self.when(span, was_false, body);
        let (now, body) = (self.name(at, NOW, order), self.body(span, vec![work]));
        self.when(span, now, body)
    }

    /// Stores what this madi saw and leaves "now" true only when the work is due.
    fn store(&mut self, at: Span, order: usize) -> Stmt {
        let (target, now) = (self.name(at, BEFORE, order), self.name(at, NOW, order));
        let seen = self.write(at, target, now);
        let (target, no) = (self.name(at, NOW, order), self.truth(at, false));
        let done = self.write(at, target, no);
        let (target, now) = (self.name(at, BEFORE, order), self.name(at, NOW, order));
        let first = self.write(at, target, now);
        let (was_true, then_body, else_body) = (self.name(at, BEFORE, order), self.body(at, vec![seen, done]), self.body(at, vec![first]));
        Stmt::If {
            id: self.next(), span: at, mood: Mood::Declarative, condition: was_true, then_body,
            else_body: Some(else_body), else_is_chain: false,
        }
    }

    fn if_due(&mut self, span: Span, at: Span, order: usize, stmts: Vec<Stmt>) -> Stmt {
        let body = self.body(span, stmts);
        self.if_due_body(span, at, order, body)
    }
}

fn bodies(program: &CanonProgram) -> impl Iterator<Item = &[Stmt]> {
    std::iter::once(program.root_stmts.as_slice()).chain(program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)|
        matches!(seed.seed_kind, SeedKind::Umjikssi).then(|| seed.body.as_ref()).flatten().map(|body| body.stmts.as_slice())))
}

fn conditions(stmts: &[Stmt]) -> impl Iterator<Item = &Expr> {
    stmts.iter().filter_map(|stmt| match stmt { Stmt::HookWhenBecomes { condition, .. } => Some(condition), _ => None })
}

/// One key for each hook, made from its condition and not from its place: a
/// running source can be replaced, and a hook added or moved must not take over
/// what another one saw. Hooks with the same condition always saw the same.
fn keys(program: &CanonProgram, source: &str) -> Vec<String> {
    let mut seen = BTreeMap::<String, usize>::new();
    bodies(program).flat_map(conditions).map(|condition| {
        let text = source.get(condition.span.start..condition.span.end).unwrap_or_default();
        let text = text.split_whitespace().collect::<String>();
        let key = crate::runtime_surface::sha256_hex(text.as_bytes())[..12].to_owned();
        let count = seen.entry(key.clone()).or_insert(0);
        *count += 1;
        if *count == 1 { key } else { format!("{key}-{count}") }
    }).collect()
}

/// Names that hold what each hook saw at the end of the last madi.
pub(crate) fn saved_names(program: &CanonProgram, source: &str) -> impl Iterator<Item = String> {
    keys(program, source).into_iter().map(|key| format!("{BEFORE}{key}"))
}

/// What the names called from an expression or a body do to the world.
struct Callables {
    owner: BTreeMap<String, String>, acts: BTreeSet<String>, draws: BTreeSet<String>,
    writes: BTreeMap<String, BTreeSet<String>>,
}

/// Each call takes the next random value, so a look that calls one is not only a look.
const DRAWS: [&str; 3] = ["무작위", "무작위정수", "무작위선택"];

fn draw_names() -> BTreeMap<String, String> {
    DRAWS.iter().map(|name| ((*name).to_owned(), (*name).to_owned())).collect()
}

impl Callables {
    fn of(program: &CanonProgram, world: &HashSet<String>) -> Self {
        let mut owner = BTreeMap::new();
        for TopLevelItem::SeedDef(seed) in &program.items {
            for surface in seed.callable_surface_names() { owner.insert(surface, seed.canonical_name.clone()); }
        }
        let (mut acts, mut writes, mut calls) = (BTreeSet::new(), BTreeMap::new(), BTreeMap::new());
        let (mut draws, draw_names) = (BTreeSet::new(), draw_names());
        for TopLevelItem::SeedDef(seed) in &program.items {
            let Some(body) = &seed.body else { continue; };
            let name = seed.canonical_name.clone();
            if matches!(seed.seed_kind, SeedKind::Umjikssi) {
                acts.insert(name.clone());
                let mut own = BTreeSet::new();
                collect_writes(&body.stmts, world, &mut own);
                writes.entry(name.clone()).or_insert_with(BTreeSet::new).extend(own);
            }
            if !source_calls::in_body(body, &draw_names).is_empty() { draws.insert(name.clone()); }
            calls.entry(name).or_insert_with(BTreeSet::new).extend(source_calls::in_body(body, &owner));
        }
        // A 셈씨 can call a 움직씨, so follow the calls until nothing changes.
        loop {
            let mut changed = false;
            for (name, called) in &calls {
                for inner in called {
                    if acts.contains(inner) { changed |= acts.insert(name.clone()); }
                    if draws.contains(inner) { changed |= draws.insert(name.clone()); }
                    for written in writes.get(inner).cloned().unwrap_or_default() {
                        changed |= writes.entry(name.clone()).or_insert_with(BTreeSet::new).insert(written);
                    }
                }
            }
            if !changed { break; }
        }
        Self { owner, acts, draws, writes }
    }

    fn writes_of(&self, body: &Body, world: &HashSet<String>) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        collect_writes(&body.stmts, world, &mut names);
        for called in source_calls::in_body(body, &self.owner) {
            names.extend(self.writes.get(&called).cloned().unwrap_or_default());
        }
        names
    }
}

fn collect_writes(stmts: &[Stmt], world: &HashSet<String>, names: &mut BTreeSet<String>) {
    for stmt in stmts {
        if let Stmt::Mutate { target, .. } | Stmt::ResultFlow { destination: target, .. } = stmt {
            names.extend(target_root(target).filter(|name| world.contains(*name)).map(str::to_owned));
        }
        for body in nested_bodies(stmt) { collect_writes(&body.stmts, world, names); }
    }
}

/// A condition only looks, and it is first looked at when the setup ends.
pub(crate) fn unusable_condition(program: &CanonProgram, world: &HashSet<String>) -> Option<(Span, String)> {
    if bodies(program).all(|stmts| conditions(stmts).next().is_none()) { return None; }
    let callables = Callables::of(program, world);
    bodies(program).enumerate().find_map(|(at, stmts)| {
        let mut late = BTreeSet::new();
        collect_late(stmts, world, &mut late);
        // A name made with `:=` in a 움직씨 ends with each call of it, and it
        // hides a world name of the same spelling from the condition.
        let made = if at == 0 { BTreeSet::new() } else { stmts.iter().flat_map(|stmt| match stmt {
            Stmt::Definition { name, .. } => vec![name.as_str()],
            Stmt::DeclBlock { items, .. } => items.iter().map(|item| item.name.as_str()).collect(),
            _ => Vec::new(),
        }).collect::<BTreeSet<_>>() };
        conditions(stmts).find_map(|condition| {
            if let Some(name) = source_calls::in_expr(condition, &callables.owner).into_iter().find(|name| callables.acts.contains(name)) {
                return Some((condition.span, format!(
                    "E_HOOK_CONDITION_ACTS: `이 될때`의 조건은 살피기만 합니다. 여기서 부른 `{name}`은(는) 세계를 바꿀 수 있습니다. 부른 답을 이름에 담고 조건에서는 그 이름을 견주세요")));
            }
            let drawn = source_calls::in_expr(condition, &draw_names()).into_iter().next().or_else(||
                source_calls::in_expr(condition, &callables.owner).into_iter().find(|name| callables.draws.contains(name)));
            if let Some(name) = drawn {
                return Some((condition.span, format!(
                    "E_HOOK_CONDITION_ACTS: `이 될때`의 조건은 살피기만 합니다. 여기서 부른 `{name}`은(는) 부를 때마다 다음 무작위 값을 바꿉니다. 뽑은 값을 이름에 담고 조건에서는 그 이름을 견주세요")));
            }
            if let Some(name) = read_names(program, condition).into_iter().find(|name| made.contains(name.as_str())) {
                return Some((condition.span, format!(
                    "E_HOOK_CONDITION_SETUP: `이 될때`의 조건은 움직씨 안에서 `:=`로 만든 `{name}`을(를) 읽지 못합니다. 조건은 마디가 끝날 때 살피기 때문입니다. `{name}`을(를) 맨 위의 `채비 {{ … }}.`에 적고 움직씨 안의 그 줄은 지우세요")));
            }
            let name = read_names(program, condition).into_iter().find(|name| late.contains(name.as_str()))?;
            Some((condition.span, format!(
                "E_HOOK_CONDITION_SETUP: `이 될때`는 첫 마디 앞에서도 조건을 살핍니다. `{name}`의 처음 값을 `채비 {{ … }}.` 안에 적으세요")))
        })
    })
}

/// Names first written below the setup, in a hook or a branch as well: they
/// have no value yet when a condition is first looked at.
fn collect_late<'a>(stmts: &'a [Stmt], world: &HashSet<String>, names: &mut BTreeSet<&'a str>) {
    for stmt in stmts {
        if let Stmt::Mutate { target, .. } = stmt {
            names.extend(target_root(target).filter(|name| !world.contains(*name)));
        }
        if let Stmt::Hook { body, .. } | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. } = stmt {
            collect_late(&body.stmts, world, names);
        }
        for body in nested_bodies(stmt) { collect_late(&body.stmts, world, names); }
    }
}

/// A name of another module has an address of its own in the linked source.
/// The module is not known here, so only the written name is shown.
fn written(name: &str) -> String {
    let rest = name.strip_prefix("__ddn_mod_").and_then(|rest| rest.split_once('_'))
        .filter(|(mark, rest)| mark.len() == 24 && mark.bytes().all(|byte| byte.is_ascii_hexdigit()) && !rest.is_empty());
    match rest { Some((_, rest)) => format!("`{rest}`(다른 모듬의 이름)"), None => format!("`{name}`") }
}

/// The name of the marker that stops a madi when two hooks would write one name.
pub(crate) const CLASH: &str = "될때겹침#";

/// The linked source of a work with modules holds addresses in place of some names.
pub(crate) fn without_addresses(text: &str) -> String {
    let (mut shown, mut rest) = (String::new(), text);
    while let Some(at) = rest.find("__ddn_mod_") {
        let after = &rest[at + "__ddn_mod_".len()..];
        let mark = after.bytes().take_while(u8::is_ascii_hexdigit).count();
        shown.push_str(&rest[..at]);
        if mark == 24 && after[mark..].starts_with('_') { rest = &after[mark + 1..]; } else { shown.push_str("__ddn_mod_"); rest = after; }
    }
    shown + rest
}

/// How a hook is named in a message: its condition as written, cut when long.
fn shown(source: &str, condition: &Expr) -> String {
    let text = source.get(condition.span.start..condition.span.end).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    let text = bracketed(&without_addresses(&text));
    if text.chars().count() > 50 { format!("{}…)", text.chars().take(48).collect::<String>()) } else { text }
}

/// The span of a condition leaves out some of its own brackets: the outer
/// pair, and the first or last one when an operand is itself bracketed.
/// Put back what is missing, so that the message shows what was written.
fn bracketed(text: &str) -> String {
    let (mut depth, mut missing, mut quoted) = (0usize, 0usize, false);
    // Where the first bracket closes: at the very end only when one pair holds it all.
    let mut first_close = None;
    for (at, letter) in text.char_indices() {
        match letter {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                if depth == 0 { missing += 1; } else {
                    depth -= 1;
                    if depth == 0 && first_close.is_none() { first_close = Some(at); }
                }
            }
            _ => {}
        }
    }
    let whole = missing == 0 && depth == 0 && text.starts_with('(') && first_close == Some(text.len() - 1);
    if whole { return text.to_string(); }
    format!("({}{}{})", "(".repeat(missing), text, ")".repeat(depth))
}

/// What to do about two hooks that write one name. Putting the work in one
/// hook comes first: a `매마디` would do it again in every madi.
fn clash_advice(source: &str, names: &str, first: &str, second: &str) -> String {
    if crate::ddn_runtime::first_callable_header_requires_context(source) {
        if first == second {
            return format!("同じ条件の `{first}になったとき` を一つにまとめ、{names} を一度だけ変更してください。");
        }
        return format!("例: `{first}になったとき {{ {second}なら {{ … }} そうでなければ {{ … }}. }}.`");
    }
    if first == second {
        return format!("조건이 같은 `{first}이 될때`를 두 번 적었습니다. 두 몸을 `될때` 하나에 모아 {names}을(를) 한 번만 바꾸세요");
    }
    format!("부딪힌 것은 `{first}이 될때`와 `{second}이 될때`입니다. {names}을(를) 바꾸는 일을 `될때` 하나에 모으세요. 본보기: `{first}이 될때 {{ {second}이면 {{ … }} 아니면 {{ … }}. }}.`")
}

/// Told before the run: these two stop the madi in which both turn true.
pub(crate) fn shared_write_warnings(program: &CanonProgram, source: &str, world: &HashSet<String>) -> Vec<crate::ddn_runtime::DdnParseWarning> {
    if bodies(program).all(|stmts| conditions(stmts).next().is_none()) { return Vec::new(); }
    let callables = Callables::of(program, world);
    let mut warnings = Vec::new();
    for stmts in bodies(program) {
        let hooks = stmts.iter().filter_map(|stmt| match stmt {
            Stmt::HookWhenBecomes { condition, body, .. } => Some(((), condition, callables.writes_of(body, world))),
            _ => None,
        }).collect::<Vec<_>>();
        for later in 1..hooks.len() {
            for earlier in 0..later {
                let shared = hooks[earlier].2.intersection(&hooks[later].2).map(|name| written(name)).collect::<Vec<_>>();
                if shared.is_empty() { continue; }
                let names = shared.join(", ");
                let advice = clash_advice(source, &names, &shown(source, hooks[earlier].1), &shown(source, hooks[later].1));
                warnings.push(crate::ddn_runtime::DdnParseWarning {
                    code: "W_HOOK_WRITE_SHARED".to_owned(),
                    message: format!("`이 될때` 둘이 같은 이름을 바꿉니다: {names}. 한 마디에 함께 참이 되면 그 마디에서 멈춥니다. {advice}"),
                    span_start: hooks[later].1.span.start, span_end: hooks[later].1.span.end,
                });
            }
        }
    }
    warnings
}

pub(crate) fn clash_message(names: &str) -> String {
    format!("E_HOOK_WRITE_CLASH: 한 마디에 함께 참이 된 `이 될때` 둘이 같은 이름을 바꾸려고 합니다: {names}")
}

/// What one body with hooks needs around its other statements.
struct Rewritten { names: Vec<DeclItem>, first: Stmt, work: Vec<Stmt>, look: Stmt }

fn take_hooks(stmts: &mut Vec<Stmt>) -> Vec<Hook> {
    let mut hooks = Vec::new();
    *stmts = std::mem::take(stmts).into_iter().filter_map(|stmt| match stmt {
        Stmt::HookWhenBecomes { span, condition, body, .. } => { hooks.push(Hook { span, condition, body }); None },
        other => Some(other),
    }).collect();
    hooks
}

/// Returns the program to run, or `None` when the source has no such hook.
///
/// A hook stands at the root of a source, or directly in the 움직씨 a saved
/// work starts from. The runner refuses one that turns up in another 움직씨.
pub(crate) fn lower(program: &CanonProgram, source: &str, world: &HashSet<String>) -> Option<CanonProgram> {
    let keys = keys(program, source);
    if keys.is_empty() { return None; }
    let mut lowered = program.clone();
    let mut nodes = Nodes { last: FIRST_ID, quiet: FIRST_QUIET_ID, keys };
    let callables = Callables::of(program, world);
    let (mut names, mut order) = (Vec::new(), 0);

    let hooks = take_hooks(&mut lowered.root_stmts);
    let root = (!hooks.is_empty()).then(|| rewrite(&mut nodes, hooks, &mut order, &callables, world, source));
    for TopLevelItem::SeedDef(seed) in &mut lowered.items {
        if !matches!(seed.seed_kind, SeedKind::Umjikssi) { continue; }
        let Some(body) = &mut seed.body else { continue; };
        let hooks = take_hooks(&mut body.stmts);
        if hooks.is_empty() { continue; }
        let part = rewrite(&mut nodes, hooks, &mut order, &callables, world, source);
        names.extend(part.names);
        body.stmts.insert(0, part.first);
        body.stmts.extend(part.work);
        body.stmts.push(part.look);
    }
    let after_setup = lowered.root_stmts.iter()
        .rposition(|stmt| matches!(stmt, Stmt::DeclBlock { .. } | Stmt::Definition { .. } | Stmt::DerivedBinding { .. }))
        .map_or(0, |at| at + 1);
    if let Some(part) = root {
        names.extend(part.names);
        lowered.root_stmts.insert(after_setup, part.first);
        lowered.root_stmts.extend(part.work);
        lowered.root_stmts.push(part.look);
    }
    let start = names.first()?.span;
    lowered.root_stmts.insert(after_setup, Stmt::DeclBlock {
        id: nodes.next(), span: start, mood: Mood::Declarative, kind: DeclKind::Gureut, items: names,
    });
    Some(lowered)
}

fn rewrite(
    nodes: &mut Nodes, hooks: Vec<Hook>, order: &mut usize, callables: &Callables, world: &HashSet<String>, source: &str,
) -> Rewritten {
    let base = *order;
    *order += hooks.len();
    let start = hooks[0].span;
    let conditions = hooks.iter().map(|hook| hook.condition.clone()).collect::<Vec<_>>();
    let writes = hooks.iter().map(|hook| callables.writes_of(&hook.body, world)).collect::<Vec<_>>();
    let (mut names, mut first, mut sample, mut look) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut works = Vec::new();

    // Every copy of a condition keeps its node ids: the copies read the same
    // names, so what the compiler settles for one holds for all of them.
    for (at_order, condition) in conditions.iter().enumerate() {
        let (at, order) = (condition.span, base + at_order);
        names.push(DeclItem {
            id: nodes.next(), span: at, name: format!("{BEFORE}{}", nodes.keys[order]),
            kind: DeclKind::Gureut, type_ref: TypeRef::Named("참거짓".to_owned()), value: Some(nodes.truth(at, false)),
        });
        let (target, yes) = (nodes.name(at, BEFORE, order), nodes.truth(at, true));
        let seen = nodes.write(at, target, yes);
        let seen = nodes.body(at, vec![seen]);
        first.push(nodes.when(at, condition.clone(), seen));
        let target = nodes.name(at, NOW, order);
        sample.push(nodes.write(at, target, condition.clone()));
    }
    for later in 1..hooks.len() {
        for earlier in 0..later {
            let shared = writes[earlier].intersection(&writes[later]).cloned().collect::<Vec<_>>();
            if shared.is_empty() { continue; }
            let at = hooks[later].span;
            let stop = Stmt::Pragma { id: nodes.next(), span: at, name: CLASH.to_owned(), args: {
                let names = shared.iter().map(|name| written(name)).collect::<Vec<_>>().join(", ");
                let advice = clash_advice(source, &names, &shown(source, &conditions[earlier]), &shown(source, &conditions[later]));
                format!("{names}. {advice}")
            } };
            let inner = nodes.if_due(at, conditions[later].span, base + later, vec![stop]);
            sample.push(nodes.if_due(at, conditions[earlier].span, base + earlier, vec![inner]));
        }
    }
    for (at_order, hook) in hooks.into_iter().enumerate() {
        let at = hook.condition.span;
        let (store, now) = (nodes.store(at, base + at_order), nodes.name(at, NOW, base + at_order));
        let due = nodes.when(hook.span, now, hook.body);
        works.push(nodes.quiet_hook(hook.span, vec![store, due]));
    }
    for (at_order, condition) in conditions.into_iter().enumerate() {
        let (at, order) = (condition.span, base + at_order);
        let target = nodes.name(at, BEFORE, order);
        let still = nodes.write(at, target, condition);
        let (seen, still) = (nodes.name(at, BEFORE, order), nodes.body(at, vec![still]));
        look.push(nodes.when(at, seen, still));
    }
    // Derived names settle before the sample and before the last look only.
    let sample = nodes.root_hook(start, HookKind::EveryMadi, sample);
    Rewritten {
        names,
        first: nodes.root_hook(start, HookKind::Start, first),
        work: std::iter::once(sample).chain(works).collect(),
        look: nodes.root_hook(start, HookKind::EveryMadi, look),
    }
}

#[cfg(test)]
mod tests {
    use crate::ddn_runtime::{DdnProgram, DdnRunner};
    use ddonirang_core::{platform::{DetNuri, Nuri}, signals::VecSignalSink};
    use std::collections::HashMap;

    /// Shows what each madi says. The world is all that passes from one madi
    /// to the next: a new runner each time stands for a reopened work.
    #[test]
    fn a_message_shows_the_condition_with_its_brackets() {
        for (cut, written) in [
            ("물 >= 2", "(물 >= 2)"), ("(물 >= 2)", "(물 >= 2)"), ("물 + 1) > 2", "((물 + 1) > 2)"),
            ("물 > 1) 그리고 (물 > 0", "((물 > 1) 그리고 (물 > 0))"), ("4 <= ((값=물) 두배", "(4 <= ((값=물) 두배))"),
            ("(값=물) 두배) >= 4", "(((값=물) 두배) >= 4)"), ("(물) + (불)", "((물) + (불))"), ("((물) + 1)", "((물) + 1)"), ("((물) + 1) > (2)", "(((물) + 1) > (2))"), ("글 == \")\"", "(글 == \")\")"),
        ] {
            assert_eq!(super::bracketed(cut), written);
        }
        let clash = run("(값:바른수) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }.\n채비 { 물 := 0. 답 := 0. }.\n(매마디)마다 { 물 <- 물 + 1. }.\n(((값=물) 두배) >= 4)이 될때 { 답 <- 1. }.\n((물 + 1) > 2)이 될때 { 답 <- 2. }.", 4).unwrap_err();
        assert!(clash.contains("`(((값=물) 두배) >= 4)이 될때`와 `((물 + 1) > 2)이 될때`"), "{clash}");
    }

    fn run(source: &str, madis: u64) -> Result<Vec<Vec<String>>, String> { run_from(source, None, madis) }

    /// `start` names the 움직씨 a work with files starts from.
    fn run_from(source: &str, start: Option<&str>, madis: u64) -> Result<Vec<Vec<String>>, String> {
        let program = DdnProgram::from_v25_source(source, "when-becomes.ddn")?;
        let mut world = DetNuri::new();
        let mut shown = Vec::new();
        for madi in 0..madis {
            let input = ddonirang_core::InputSnapshot {
                tick_id: madi, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
                last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
                ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
            };
            let runner = match start {
                Some(start) => DdnRunner::new(program.clone(), start).with_named_entry_after_definitions(),
                None => DdnRunner::new(program.clone(), "매마디"),
            };
            let mut runner = runner;
            let output = runner
                .run_update(world.world(), &input, &HashMap::new()).map_err(|error| error.to_string())?;
            shown.push(output.display_outputs.iter().map(|row| row.text.clone()).collect());
            world.apply_patch(&output.patch, madi, &mut VecSignalSink::default());
        }
        Ok(shown)
    }

    fn said(rows: &[&str]) -> Vec<Vec<String>> {
        rows.iter().map(|row| row.split_whitespace().map(str::to_owned).collect()).collect()
    }

    #[test]
    fn a_hook_works_once_when_its_condition_turns_true() {
        let source = "채비 { 값 := 0. }.\n(매마디)마다 { 값 <- 값 + 1. }.\n(값 >= 2)이 될때 { \"둘\" 보여주기. }.";
        assert_eq!(run(source, 4).unwrap(), said(&["", "둘", "", ""]));
        let already = "채비 { 값 := 5. }.\n(매마디)마다 { 값 <- 값 + 1. }.\n(값 >= 2)이 될때 { \"둘\" 보여주기. }.";
        assert_eq!(run(already, 3).unwrap(), said(&["", "", ""]));
    }

    #[test]
    fn a_finished_call_leaves_only_itself_and_the_hook_works_on_once() {
        let head = "채비 { 값 := 0. }.\n() 알리기:움직씨 := { \"가\" 보여주기. (값 >= 2)이면 { 마침. }. \"뒤\" 보여주기. }.\n(매마디)마다 { 값 <- 값 + 1. }.\n";
        let source = format!("{head}(값 >= 2)이 될때 {{ () 알리기. \"다\" 보여주기. }}.\n(값 >= 2)이 될때 {{ \"나\" 보여주기. }}.");
        assert_eq!(run(&source, 4).unwrap(), said(&["", "가 다 나", "", ""]));
        // No word leaves the hook itself early.
        for early in ["() 돌려줘", "마침", "건너뛰기"] {
            let source = format!("채비 {{ 값 := 0. }}.\n(값 >= 2)이 될때 {{ \"가\" 보여주기. {early}. \"뒤\" 보여주기. }}.");
            assert!(run(&source, 1).unwrap_err().contains("정해진 때에 하는 일은 중간에 끝내지 않습니다"), "{early}");
        }
    }

    #[test]
    fn a_derived_function_stores_its_answer_with_either_arrow_but_never_the_world() {
        let head = "채비 { 물 := 9. }.\n(양:바른수~을~를) 잔량:바른수:셈씨 := ";
        let tail = "\n용량 <<- (1) 잔량.\n용량 보여주기.";
        for body in ["{ 잔량 <- 9 - 양. }.", "{ 9 - 양 -> 잔량. }.", "{ 물 - 양 -> 잔량. }."] {
            assert_eq!(run(&format!("{head}{body}{tail}"), 1).unwrap(), said(&["8"]), "{body}");
        }
        // A 셈씨 that changes the world is refused as one, wherever it is used.
        for body in ["{ 물 <- 물 - 양. 잔량 <- 물. }.", "{ 물 - 양 -> 물. 잔량 <- 물. }."] {
            assert!(run(&format!("{head}{body}{tail}"), 1).unwrap_err().contains("E_SEMSSI_WORLD_WRITE"), "{body}");
        }
        // A derived value calls a 셈씨 only: a 움직씨 that changes the world is no part of it.
        let acts = "채비 { 물 := 9. }.\n(양:바른수~을~를) 덜기:바른수:움직씨 := { 물 <- 물 - 양. 물 -> 덜기. }.\n용량 <<- (1) 덜기.\n용량 보여주기.";
        assert!(run(acts, 1).unwrap_err().contains("E_DERIVED_EFFECT"));
    }

    #[test]
    fn a_work_reads_the_derived_value_the_sample_read() {
        let source = "채비 { 값 := 0. 표 := 0. 두배:바른수. }.\n두배 <<- 표 * 2.\n(매마디)마다 { 값 <- 값 + 1. }.\n(값 == 2)이 될때 { 표 <- 5. }.\n(값 == 2)이 될때 { 두배 보여주기. }.";
        assert_eq!(run(source, 3).unwrap(), said(&["", "0", ""]));
    }

    #[test]
    fn a_condition_may_not_draw_or_read_a_name_a_hook_makes() {
        let draws = "채비 { 값 := 0. }.\n(((1, 6) 무작위정수) == 9)이 될때 { 값 보여주기. }.";
        assert!(run(draws, 1).unwrap_err().contains("E_HOOK_CONDITION_ACTS"));
        let hidden = "() 뽑기:바른수:셈씨 := { 뽑기 <- (1, 6) 무작위정수. }.\n채비 { 값 := 0. }.\n((() 뽑기) == 9)이 될때 { 값 보여주기. }.";
        assert!(run(hidden, 1).unwrap_err().contains("E_HOOK_CONDITION_ACTS"));
        // `<-` changes a name that is there: a name nothing made is refused as unknown.
        let late = "(매마디)마다 { 글 <- \"가\". }.\n(글 == \"가\")이 될때 { \"아\" 보여주기. }.";
        assert!(run(late, 1).unwrap_err().contains("E_CHECK_UNKNOWN_NAME"));
    }

    #[test]
    fn a_name_of_another_module_is_shown_as_written() {
        assert_eq!(super::written("__ddn_mod_0123456789abcdef01234567_점수"), "`점수`(다른 모듬의 이름)");
        assert_eq!(super::written("점수"), "`점수`");
        assert_eq!(super::written("__ddn_mod_짧음_점수"), "`__ddn_mod_짧음_점수`");
        assert_eq!(super::without_addresses("(__ddn_mod_0123456789abcdef01234567_점수 >= 2 그리고 __ddn_mod_x)"), "(점수 >= 2 그리고 __ddn_mod_x)");
    }

    #[test]
    fn two_hooks_that_can_write_one_name_are_told_before_the_run() {
        let head = "채비 { 값 := 0. 답 := 0. }.\n(매마디)마다 { 값 <- 값 + 1. }.\n(값 >= 3)이 될때 { 답 <- 1. }.\n";
        let warned = |source: &str| DdnProgram::from_v25_source(source, "when-becomes.ddn").unwrap().parse_warnings().iter()
            .filter(|warning| warning.code == "W_HOOK_WRITE_SHARED").map(|warning| {
                assert!(source[warning.span_start..warning.span_end].contains("값 >="), "{}", &source[warning.span_start..warning.span_end]);
                warning.message.clone()
            }).collect::<Vec<_>>();
        let apart = format!("{head}(값 >= 2)이 될때 {{ 답 <- 2. }}.");
        let told = warned(&apart);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("`답`") && told[0].contains("`(값 >= 3)이 될때`") && told[0].contains("`(값 >= 2)이 될때`"), "{told:?}");
        // It is told, not refused: the two turn true in different madis here.
        assert_eq!(run(&apart, 4).unwrap(), said(&["", "", "", ""]));
        let same = format!("{head}(값 >= 3)이 될때 {{ 답 <- 2. }}.");
        assert!(warned(&same)[0].contains("두 번 적었습니다"), "{:?}", warned(&same));
        let clash = run(&same, 3).unwrap_err();
        assert!(clash.starts_with("E_HOOK_WRITE_CLASH") && clash.contains("두 번 적었습니다"), "{clash}");
        assert!(warned(&format!("{head}(값 >= 2)이 될때 {{ \"둘\" 보여주기. }}.")).is_empty());
    }

    #[test]
    fn a_hook_stands_at_the_root_or_in_the_start_and_the_start_is_not_called() {
        let aside = "채비 { 값 := 0. }.\n() 곁일:움직씨 := { (매마디)마다 { 값 <- 값 + 1. }. }.\n() 곁일.\n값 보여주기.";
        assert!(run(aside, 1).unwrap_err().contains("E_PROJECT_HOOK_OUTSIDE_SELECTED_START"));
        // A 셈씨 whose hook changes the world is refused for the change first.
        let counted = "채비 { 값 := 0. }.\n() 살핌:바른수:셈씨 := { (매마디)마다 { 값 <- 값 + 1. }. 살핌 <- 값. }.\n값 보여주기.";
        assert!(run(counted, 1).unwrap_err().contains("E_SEMSSI_WORLD_WRITE"));
        for hook in ["(매마디)마다", "(값 == 1)이 될때"] {
            let quiet = format!("채비 {{ 값 := 0. }}.\n() 살핌:바른수:셈씨 := {{ {hook} {{ 곁 := 1. }}. 살핌 <- 값. }}.\n값 보여주기.");
            assert!(run(&quiet, 1).unwrap_err().contains("E_PROJECT_HOOK_OUTSIDE_SELECTED_START"), "{hook}");
        }
        let other = "채비 { 값 := 0. }.\n곁일:움직씨 := { (매마디)마다 { 값 <- 값 + 1. }. }.\n실행:움직씨 := { 값 <- 값 + 1. }.";
        assert!(run_from(other, Some("실행"), 1).unwrap_err().contains("E_PROJECT_HOOK_OUTSIDE_SELECTED_START"));
        let called = "채비 { 값 := 0. }.\n다시:움직씨 := { () 실행. }.\n실행:움직씨 := { (매마디)마다 { 값 <- 값 + 1. }. }.";
        assert!(run_from(called, Some("실행"), 1).unwrap_err().contains("E_PROJECT_HOOK_START_ORDINARY_CALL"));
        let plain = "채비 { 값 := 0. }.\n실행:움직씨 := { (매마디)마다 { 값 <- 값 + 1. 값 보여주기. }. }.";
        assert_eq!(run_from(plain, Some("실행"), 2).unwrap(), said(&["1", "2"]));
    }

    #[test]
    fn a_condition_may_not_read_a_name_made_in_the_start() {
        for setup in ["채비 { 값 := 0. }.", "채비 { 값 := 0. 한도 := 9. }."] {
            let source = format!("{setup}\n실행:움직씨 := {{\n한도 := 3.\n값 <- 값 + 1.\n(값 >= 한도)이 될때 {{ 값 보여주기. }}.\n}}.");
            let refused = run_from(&source, Some("실행"), 1).unwrap_err();
            assert!(refused.contains("E_HOOK_CONDITION_SETUP") && refused.contains("`한도`"), "{refused}");
        }
    }

    #[test]
    fn a_hook_that_undoes_its_condition_works_again() {
        let source = "채비 { 값 := 0. }.\n(매마디)마다 { 값 <- 값 + 1. }.\n(값 >= 3)이 될때 { \"넘침\" 보여주기. 값 <- 2. }.";
        assert_eq!(run(source, 5).unwrap(), said(&["", "", "넘침", "넘침", "넘침"]));
    }

    #[test]
    fn a_hook_woken_by_another_works_in_the_next_madi_in_either_order() {
        let head = "채비 { 값 := 0. 표 := 0. }.\n(매마디)마다 { 값 <- 값 + 1. }.\n";
        let (wakes, woken) = ("(값 >= 2)이 될때 { 표 <- 1. }.\n", "(표 == 1)이 될때 { \"깨움\" 보여주기. }.\n");
        for source in [format!("{head}{wakes}{woken}"), format!("{head}{woken}{wakes}")] {
            assert_eq!(run(&source, 4).unwrap(), said(&["", "", "깨움", ""]));
        }
    }

    #[test]
    fn a_condition_reads_the_settled_derived_value() {
        let source = "채비 { 값 := 0. 두배:바른수. }.\n두배 <<- 값 * 2.\n(매마디)마다 { 값 <- 값 + 1. }.\n(두배 == 4)이 될때 { 값 보여주기. }.";
        assert_eq!(run(source, 4).unwrap(), said(&["", "2", "", ""]));
    }

    #[test]
    fn two_hooks_may_not_write_one_name_in_one_madi() {
        let head = "채비 { 값 := 0. 답 := 0. }.\n(매마디)마다 { 값 <- 값 + 1. }.\n(값 == 2)이 될때 { 답 <- 1. }.\n";
        let clash = run(&format!("{head}(값 >= 2)이 될때 {{ 답 <- 2. }}."), 3).unwrap_err();
        assert!(clash.starts_with("E_HOOK_WRITE_CLASH") && clash.contains("`답`"), "{clash}");
        assert!(run(&format!("{head}(값 == 3)이 될때 {{ 답 <- 2. }}."), 4).is_ok());
    }

    #[test]
    fn a_condition_only_looks_and_starts_from_the_setup() {
        let acts = "채비 { 값 := 0. }.\n() 늘리기:바른수:움직씨 := { 값 <- 값 + 1. 값 -> 늘리기. }.\n() 살피기:바른수:셈씨 := { () 늘리기 -> 살피기. }.\n((() 살피기) > 2)이 될때 { 값 보여주기. }.";
        // The 셈씨 between is refused first: it changes the world through what it calls.
        assert!(run(acts, 1).unwrap_err().contains("E_SEMSSI_WORLD_WRITE"));
        for through in ["", "() 거치기:바른수:움직씨 := { () 늘리기 -> 거치기. }.\n"] {
            let called = if through.is_empty() { "늘리기" } else { "거치기" };
            let acts = format!("채비 {{ 값 := 0. }}.\n() 늘리기:바른수:움직씨 := {{ 값 <- 값 + 1. 값 -> 늘리기. }}.\n{through}((() {called}) > 2)이 될때 {{ 값 보여주기. }}.");
            assert!(run(&acts, 1).unwrap_err().contains("E_HOOK_CONDITION_ACTS"), "{called}");
        }
        // `<-` changes a name that is there: a name nothing made is refused as unknown.
        let late = "값 <- 0.\n(값 == 1)이 될때 { 값 보여주기. }.";
        assert!(run(late, 1).unwrap_err().contains("E_CHECK_UNKNOWN_NAME"));
        let inner = "채비 { 값 := 0. }.\n(매마디)마다 { (값 == 1)이 될때 { 값 보여주기. }. }.";
        let nested = run(inner, 1).unwrap_err();
        assert!(nested.contains("E_HOOK_NESTED") && nested.contains("`(매마디)마다` 안에 `(값 == 1)이 될때`로 시작하는 일"), "{nested}");
        // A branch that never runs is refused too: the check is before the run.
        let unrun = "채비 { 값 := 0. }.\n(값 == 9)이면 { (매마디)마다 { 값 보여주기. }. }.";
        assert!(run(unrun, 1).unwrap_err().contains("E_HOOK_NESTED"));
        // A branch or a loop inside a hook stays as it was.
        let kept = "채비 { 값 := 0. }.\n(매마디)마다 { (값 == 0)이면 { (번) 1..=2에 대해 { 번 보여주기. }. }. }.";
        assert_eq!(run(kept, 1).unwrap(), said(&["1\n2"]));
    }

    #[test]
    fn the_written_source_stays_as_written() {
        let source = "채비 { 값 := 0. }.\n(값 == 1)이 될때 { 값 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "when-becomes.ddn").unwrap();
        let text = program.canonical_ddn();
        assert!(text.contains("이 될때") && !text.contains('#'), "{text}");
        assert_eq!(program.execution_mode_decision().mode, ddonirang_lang::ExecutionMode::Live);
    }

    /// A replaced source keeps the world, so each hook must find its own value.
    #[test]
    fn a_hook_keeps_its_saved_name_when_others_move() {
        let head = "채비 { 값 := 0. }.\n";
        let (first, second) = ("(값 >= 2)이 될때 { 1 보여주기. }.\n", "(값 >= 5)이 될때 { 2 보여주기. }.\n");
        let names = |source: &str| {
            let program = DdnProgram::from_v25_source(source, "when-becomes.ddn").unwrap();
            let mut names = super::saved_names(program.authored_program(), source).collect::<Vec<_>>();
            names.sort();
            names
        };
        let one = names(&format!("{head}{first}"));
        let both = names(&format!("{head}{first}{second}"));
        assert_eq!(both, names(&format!("{head}{second}{first}")));
        assert!(both.contains(&one[0]) && both[0] != both[1]);
        let twice = names(&format!("{head}{first}{first}"));
        assert!(twice.contains(&one[0]) && twice[0] != twice[1]);
    }
}
