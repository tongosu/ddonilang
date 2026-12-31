//! Compilation-local alternatives for a contiguous name and particle.
use super::*;
use crate::source_types::{infix_result, literal_kind, static_types_compatible, type_ref_kind, StaticType};
use unicode_normalization::UnicodeNormalization;

const STANDARD_SUFFIXES: &[&str] = &[
    "에게서", "으로", "에서", "에게", "부터", "까지", "한테",
    "를", "을", "가", "이", "은", "는", "의", "로", "와", "과", "에",
];

fn attached_type_ref(kind: &TypeRef) -> StaticType {
    if let TypeRef::Named(name) = kind {
        let canonical = match crate::stdlib::canonicalize_type_alias(name) {
            word if word == JA.rational || word == "곱수" => "수",
            word if word == JA.boolean => KO.boolean,
            word if word == JA.integer => KO.integer,
            other => other,
        };
        if name != canonical {
            return type_ref_kind(&TypeRef::Named(canonical.into()));
        }
    }
    type_ref_kind(kind)
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum TypeEvidence {
    Known(StaticType),
    Call(NodeId),
    Infix(usize),
}

#[derive(Default)]
pub(super) struct AttachedTypes {
    calls: HashMap<NodeId, (String, Span)>,
    arguments: HashMap<NodeId, TypeEvidence>,
    lexical_owners: HashMap<NodeId, Vec<NodeId>>,
    returns: HashMap<NodeId, StaticType>,
    infixes: Vec<(TypeEvidence, String, TypeEvidence)>,
}

impl AttachedTypes {
    fn evaluate(&self, evidence: &TypeEvidence) -> StaticType {
        enum Visit<'a> {
            Evidence(&'a TypeEvidence),
            Infix(usize),
        }
        let mut pending = vec![Visit::Evidence(evidence)];
        let mut results = Vec::new();
        // Aliases share the same captured expression fact. Evaluate each
        // reachable infix once, even when both operands refer to that fact.
        let mut evaluated: HashMap<usize, StaticType> = HashMap::new();
        while let Some(next) = pending.pop() {
            match next {
                Visit::Evidence(TypeEvidence::Known(kind)) => results.push(kind.clone()),
                Visit::Evidence(TypeEvidence::Call(call)) =>
                    results.push(self.returns.get(call).cloned().unwrap_or(StaticType::Unknown)),
                Visit::Evidence(TypeEvidence::Infix(index)) => {
                    if let Some(kind) = evaluated.get(index) {
                        results.push(kind.clone());
                    } else {
                        let (left, _, right) = &self.infixes[*index];
                        pending.extend([Visit::Infix(*index), Visit::Evidence(right), Visit::Evidence(left)]);
                    }
                }
                Visit::Infix(index) => {
                    let right = results.pop().expect("right operand visited");
                    let left = results.pop().expect("left operand visited");
                    let kind = infix_result(&left, &self.infixes[index].1, &right).unwrap_or(StaticType::Unknown);
                    evaluated.insert(index, kind.clone());
                    results.push(kind);
                }
            }
        }
        results.pop().unwrap_or(StaticType::Unknown)
    }
}

#[derive(Clone)]
struct Alternative {
    name: String,
    particle: Option<String>,
    name_end: usize,
    kind: TypeEvidence,
}

pub(super) struct AttachedNames {
    span: Span,
    alternatives: Vec<Alternative>,
    legacy_alternatives: usize,
}

type WrittenNames<'a> = std::collections::BTreeMap<&'a str, Vec<&'a Expr>>;

/// Names that every normally ending branch of a condition writes, with the
/// values written, or `None` when no branch ends normally.
pub(super) fn names_after(condition: &Stmt) -> Option<WrittenNames<'_>> {
    let mut exits: Vec<Option<WrittenNames<'_>>> = match condition {
        Stmt::If { then_body, else_body, .. } => vec![
            names_written(&then_body.stmts),
            else_body.as_ref().map_or(Some(WrittenNames::new()), |body| names_written(&body.stmts)),
        ],
        Stmt::Choose { branches, else_body, .. } => branches.iter().map(|branch| &branch.body).chain([else_body])
            .map(|body| names_written(&body.stmts)).collect(),
        _ => return Some(WrittenNames::new()),
    };
    let mut ending = exits.drain(..).flatten();
    let mut common = ending.next()?;
    for mut branch in ending {
        common.retain(|name, values| branch.remove(name).map(|more| values.extend(more)).is_some());
    }
    Some(common)
}

fn names_written(statements: &[Stmt]) -> Option<WrittenNames<'_>> {
    let mut written = WrittenNames::new();
    for statement in statements {
        match statement {
            Stmt::Mutate { target, value, deferred: false, keep_on_failure: None, .. } => {
                if let ExprKind::Var(name) = &target.kind { written.entry(name).or_default().push(value); }
            }
            Stmt::Break { .. } | Stmt::ContinueLoop { .. } | Stmt::Return { .. } | Stmt::Finish { .. } => return None,
            Stmt::If { .. } | Stmt::Choose { .. } => for (name, values) in names_after(statement)? {
                written.entry(name).or_default().extend(values);
            },
            _ => {}
        }
    }
    Some(written)
}

impl Parser {
    /// Spellings bound by an assignment or declaration outside the body of a
    /// named definition. Hook, loop, branch and setup bodies are included.
    pub(super) fn scan_program_names(&self) -> HashSet<String> {
        let mut names = HashSet::new();
        if self.source_epoch != SourceEpoch::V25 { return names; }
        let (mut depth, mut definition, mut parens) = (0usize, None, 0usize);
        for (index, token) in self.tokens.iter().enumerate() {
            match token.kind {
                TokenKind::LBrace => {
                    depth += 1;
                    let defines = index.checked_sub(1).is_some_and(|before|
                        matches!(self.tokens[before].kind, TokenKind::Define));
                    if definition.is_none() && defines { definition = Some(depth); }
                }
                TokenKind::RBrace => {
                    if definition == Some(depth) { definition = None; }
                    depth = depth.saturating_sub(1);
                }
                TokenKind::LParen | TokenKind::LBracket => parens += 1,
                TokenKind::RParen | TokenKind::RBracket => parens = parens.saturating_sub(1),
                TokenKind::Ident(_) if definition.is_none() && parens == 0 => {
                    let field = index.checked_sub(1).map(|before| &self.tokens[before]).is_some_and(|before|
                        matches!(before.kind, TokenKind::Dot) && before.span.end == token.span.start);
                    if field { continue; }
                    let mut next = index + 1;
                    let mut end = token.span.end;
                    if let Some(suffix) = self.tokens.get(next).filter(|suffix|
                        matches!(suffix.kind, TokenKind::Josa(_)) && suffix.span.start == end) {
                        end = suffix.span.end;
                        next += 1;
                    }
                    if self.binds_value(next) {
                        if let Some(raw) = self.source.get(token.span.start..end) {
                            names.insert(raw.nfc().collect());
                        }
                    }
                }
                _ => {}
            }
        }
        names
    }

    /// Names that a `채비` outside every body declares. Every item there starts
    /// with its name, so `이름:` is enough whatever its type spelling is.
    pub(super) fn scan_setup_names(&self) -> HashSet<String> {
        let mut names = HashSet::new();
        if self.source_epoch != SourceEpoch::V25 { return names; }
        let (mut depth, mut parens, mut setup) = (0usize, 0usize, false);
        for (index, token) in self.tokens.iter().enumerate() {
            let before = |back: usize| index.checked_sub(back).map(|at| &self.tokens[at]);
            match &token.kind {
                TokenKind::LBrace => {
                    if depth == 0 {
                        let head = if before(1).is_some_and(|token| matches!(token.kind, TokenKind::Colon)) { 2 } else { 1 };
                        setup = before(head).is_some_and(|token|
                            matches!(token.kind, TokenKind::Ident(_)) && token.raw == "채비");
                    }
                    depth += 1;
                }
                TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 { setup = false; }
                }
                TokenKind::LParen | TokenKind::LBracket => parens += 1,
                TokenKind::RParen | TokenKind::RBracket => parens = parens.saturating_sub(1),
                TokenKind::Ident(_) if setup && depth == 1 && parens == 0
                    && before(1).is_some_and(|token| matches!(token.kind, TokenKind::LBrace | TokenKind::Dot)) => {
                    let (mut next, mut end) = (index + 1, token.span.end);
                    if let Some(suffix) = self.tokens.get(next).filter(|suffix|
                        matches!(suffix.kind, TokenKind::Josa(_)) && suffix.span.start == end) {
                        end = suffix.span.end;
                        next += 1;
                    }
                    if self.binds_value(next) || self.tokens.get(next).is_some_and(|token| matches!(token.kind, TokenKind::Colon)) {
                        if let Some(raw) = self.source.get(token.span.start..end) {
                            names.insert(raw.nfc().collect());
                        }
                    }
                }
                _ => {}
            }
        }
        names
    }

    fn binds_value(&self, mut next: usize) -> bool {
        let kind = |at: usize| self.tokens.get(at).map(|token| &token.kind);
        if matches!(kind(next), Some(TokenKind::Colon)) {
            // `이름:씨 := 값.` has one type spelling before its operator.
            next += 1;
            while matches!(kind(next), Some(TokenKind::Ident(_) | TokenKind::Josa(_) | TokenKind::At | TokenKind::Slash)) {
                next += 1;
            }
        }
        match kind(next) {
            Some(TokenKind::Arrow | TokenKind::PlusArrow | TokenKind::MinusArrow
                | TokenKind::PlusEqual | TokenKind::MinusEqual) => true,
            Some(TokenKind::Define) => !matches!(kind(next + 1), Some(TokenKind::LBrace)),
            _ => false,
        }
    }

    /// A definition or hook body runs after later statements have bound their
    /// names, so such a name is a possible reading there too.
    pub(super) fn name_may_be_bound(&self, name: &str) -> bool {
        self.pattern_name_is_bound(name)
            || (self.runs_after_reading() && self.program_names.contains(name))
    }

    pub(super) fn runs_after_reading(&self) -> bool {
        self.hook_depth > 0 || !self.seed_kind_stack.is_empty()
    }

    fn attached_name_type(&self, name: &str) -> TypeEvidence {
        if let Some((scope, declarations)) = self.declared_scopes.iter().zip(&self.declared_type_scopes)
            .rev().find(|(scope, _)| scope.explicit.contains(name) || scope.ordinary.contains(name))
        {
            let explicit = declarations.get(name).map(attached_type_ref).unwrap_or(StaticType::Unknown);
            if explicit != StaticType::Unknown { return TypeEvidence::Known(explicit); }
            return scope.binding_types.get(name).cloned().unwrap_or(TypeEvidence::Known(StaticType::Unknown));
        }
        TypeEvidence::Known(match name {
            "참" | "거짓" => StaticType::Bool,
            "없음" => StaticType::None,
            _ => StaticType::Unknown,
        })
    }

    pub(super) fn note_attached_binding_type(&mut self, name: &str, value: &Expr) {
        let kind = self.attached_expression_type(value);
        if let Some(scope) = self.declared_scopes.last_mut() {
            scope.ordinary.insert(name.to_owned());
            scope.binding_types.entry(name.to_owned())
                .and_modify(|known| { if *known != kind { *known = TypeEvidence::Known(StaticType::Unknown); } })
                .or_insert(kind);
        }
    }

    fn attached_expression_type(&mut self, expr: &Expr) -> TypeEvidence {
        enum Visit<'a> {
            Expr(&'a Expr),
            Infix(&'a str),
        }
        let mut pending = vec![Visit::Expr(expr)];
        let mut inferred = Vec::new();
        while let Some(next) = pending.pop() {
            match next {
                Visit::Infix(op) => {
                    let right = inferred.pop().expect("right operand visited");
                    let left = inferred.pop().expect("left operand visited");
                    let evidence = match (&left, &right) {
                        (TypeEvidence::Known(left), TypeEvidence::Known(right)) =>
                            TypeEvidence::Known(infix_result(left, op, right).unwrap_or(StaticType::Unknown)),
                        _ => {
                            let index = self.attached_types.infixes.len();
                            self.attached_types.infixes.push((left, op.to_owned(), right));
                            TypeEvidence::Infix(index)
                        }
                    };
                    inferred.push(evidence);
                }
                Visit::Expr(expr) => match &expr.kind {
                    ExprKind::Infix { left, op, right } => {
                        pending.extend([Visit::Infix(op), Visit::Expr(right), Visit::Expr(left)]);
                    }
                    ExprKind::Var(name) => inferred.push(self.attached_name_type(name)),
                    ExprKind::Literal(value) => inferred.push(TypeEvidence::Known(literal_kind(value))),
                    ExprKind::Call { .. } => inferred.push(TypeEvidence::Call(expr.id)),
                    ExprKind::Nuance { expr, .. } => pending.push(Visit::Expr(expr)),
                    _ => inferred.push(TypeEvidence::Known(StaticType::Unknown)),
                }
            }
        }
        inferred.pop().unwrap_or(TypeEvidence::Known(StaticType::Unknown))
    }

    pub(super) fn remember_attached_call(&mut self, call: NodeId, spelling: &str, span: Span, args: &[ArgBinding]) {
        if self.source_epoch != SourceEpoch::V25 { return; }
        self.attached_types.calls.insert(call, (spelling.to_owned(), span));
        for arg in args {
            let fact = self.attached_expression_type(&arg.expr);
            self.attached_types.arguments.insert(arg.id, fact);
        }
    }

    pub(super) fn collect_attached_call_owners(&mut self, program: &CanonProgram, known: &HashSet<String>) {
        if !self.attached_names.values().any(|word|
            word.alternatives.iter().any(|a| !matches!(a.kind, TypeEvidence::Known(_)))) {
            return;
        }
        let mut candidates = HashMap::new();
        for (&id, (name, span)) in &self.attached_types.calls {
            if let Ok((owner, _)) = self.resolve_call_target(name, known, *span) {
                let nodes = self.authored_owner_candidates(name, &owner);
                if !nodes.is_empty() {
                    candidates.insert(id, nodes);
                }
            }
        }
        let owned = crate::name_resolution::locally_owned_calls(program, &self.tokens, &candidates);
        candidates.retain(|node, _| owned.contains(node));
        self.attached_types.lexical_owners = candidates;
    }

    pub(super) fn record_attached_call_return(&mut self, call: NodeId, args: &[ArgBinding]) {
        let Some(owners) = self.attached_types.lexical_owners.get(&call) else { return };
        if self.authored_call_candidates.get(&call) != Some(owners) { return; }
        let mut result = None;
        for owner in owners {
            let Some(seed) = self.registered_definitions.get(owner) else { return };
            if seed.body.is_none() || seed.params.len() != args.len() { return; }
            if !seed.params.iter().zip(args).all(|(pin, arg)| {
                let kind = self.attached_types.arguments.get(&arg.id)
                    .map(|evidence| self.attached_types.evaluate(evidence))
                    .unwrap_or(StaticType::Unknown);
                arg.resolved_pin.as_deref() == Some(&pin.pin_name)
                    && static_types_compatible(&kind, &attached_type_ref(&pin.type_ref))
            }) {
                continue;
            }
            let kind = seed.result_type.as_ref().map(attached_type_ref).unwrap_or(StaticType::Unknown);
            if kind == StaticType::Unknown || result.as_ref().is_some_and(|known| known != &kind) {
                return;
            }
            result = Some(kind);
        }
        if let Some(kind) = result {
            self.attached_types.returns.insert(call, kind);
        }
    }

    /// This token split only lets the ordinary call reader consume the argument.
    /// The underlying spelling and every in-scope alternative remain available
    /// until the call name and selected declaration's slots are known.
    pub(super) fn capture_attached_names(&mut self, token: &Token, end: usize) -> Option<(Token, Token)> {
        let start = token.span.start;
        let names = self.attached_name_candidates(start, end)?;
        let placeholder = names.alternatives.iter().find(|entry|
            STANDARD_SUFFIXES.contains(&entry.particle.as_deref().unwrap_or_default())
        ).or_else(|| names.alternatives.first())?;
        let split = placeholder.name_end;
        let value = Token {
            kind: TokenKind::Ident(placeholder.name.clone()),
            raw: self.source[start..split].to_owned(),
            span: crate::lexer::Span::new(start, split),
        };
        let suffix = Token {
            kind: TokenKind::Josa(placeholder.particle.clone()?),
            raw: self.source[split..end].to_owned(),
            span: crate::lexer::Span::new(split, end),
        };
        self.attached_names.insert(start, names);
        Some((value, suffix))
    }

    // Only the checked single-value bare lane supplies this whole-only
    // candidate. The ordinary positional call syntax remains unchanged.
    pub(super) fn remember_whole_bare_name(&mut self, expr: &Expr) {
        let ExprKind::Var(name) = &expr.kind else { return };
        let alternative = Alternative {
            kind: self.attached_name_type(name),
            name: name.clone(),
            particle: None,
            name_end: expr.span.end,
        };
        self.attached_names.entry(expr.span.start).or_insert(AttachedNames {
            span: expr.span,
            alternatives: vec![alternative],
            legacy_alternatives: 0,
        });
    }

    pub(super) fn remember_positional_attached_names(&mut self, args: &[ArgBinding]) {
        if self.source_epoch != SourceEpoch::V25 { return; }
        for arg in args {
            if arg.josa.is_some() || arg.resolved_pin.is_some() || arg.expr.source_group_span.is_some()
                || !matches!(arg.expr.kind, ExprKind::Var(_)) {
                continue;
            }
            let span = arg.expr.span;
            if let Some(names) = self.attached_name_candidates(span.start, span.end) {
                self.attached_names.insert(span.start, names);
            }
        }
    }

    fn attached_name_candidates(&self, start: usize, end: usize) -> Option<AttachedNames> {
        let raw = self.source.get(start..end)?;
        let whole: String = raw.nfc().collect();
        let bound_prefixes: std::collections::BTreeSet<_> = self.declared_scopes.iter()
            .flat_map(|scope| scope.explicit.iter().chain(&scope.ordinary))
            .filter_map(|name| {
                let suffix = whole.strip_prefix(name.as_str())?;
                suffix.starts_with(|ch: char| ch.is_alphabetic() || ch == '_').then_some(name)
            }).collect();
        let offsets = authored_offsets(raw, &whole);
        let mut alternatives = Vec::new();
        for name in bound_prefixes {
            let offset = if whole == raw {
                name.len()
            } else {
                *offsets.get(&name.len())?
            };
            alternatives.push(Alternative {
                kind: self.attached_name_type(name),
                name: name.clone(),
                particle: Some(whole[name.len()..].to_owned()),
                name_end: start + offset,
            });
        }
        if alternatives.is_empty() { return None; }
        let legacy_alternatives = alternatives.iter().filter(|entry|
            STANDARD_SUFFIXES.contains(&entry.particle.as_deref().unwrap_or_default())
        ).count();
        if self.name_may_be_bound(&whole) {
            alternatives.push(Alternative {
                kind: self.attached_name_type(&whole),
                name: whole,
                particle: None,
                name_end: end,
            });
        }
        Some(AttachedNames { span: Span::new(start, end), alternatives, legacy_alternatives })
    }

    pub(super) fn explicit_call_particle(&mut self, expected: &str) -> Result<String, ParseError> {
        let particle = match &self.current().kind {
            TokenKind::Josa(particle) => particle.clone(),
            // The already-lexed identifier may be a custom particle written
            // after whitespace. Only an explicit '~' enables this reading.
            TokenKind::Ident(_) if self.source_epoch == SourceEpoch::V25 => self.current().raw.clone(),
            _ => return Err(self.error(expected)),
        };
        self.advance();
        Ok(particle)
    }

    /// Use the sealed DDL's pins before its surface name is projected to
    /// the original definition. General calls still use the later binder.
    pub(super) fn resolve_registered_attached_arguments(
        &mut self, args: &mut [ArgBinding], call: NodeId, span: Span, callable: &str,
    ) -> Result<(), ParseError> {
        let Some(context) = self.public_callable_context.as_ref() else { return Ok(()) };
        let Some(activation) = context.activation.as_ref() else { return Ok(()) };
        let surface = match callable.split_once('.') {
            Some((alias, surface)) if alias == activation.local_name => surface,
            None => callable,
            _ => return Ok(()),
        };
        let Some(projection) = context.projections.iter().find(|seed| seed.canonical_name == surface) else {
            return Ok(());
        };
        let signatures = HashMap::from([(callable.to_owned(), projection.params.clone())]);
        self.resolve_attached_arguments(args, call, span, callable, &signatures)
    }

    /// `이전표적 읽기` with both `이전` and `이전표적` in scope is cut into a name
    /// and a particle. A call with one plain slot takes no particle, so say how
    /// to keep the whole name together instead of refusing the slot.
    pub(super) fn whole_name_read_as_particle(&self, args: &[ArgBinding], callable: &str) -> Option<ParseError> {
        let [arg] = args else { return None };
        let particle = arg.josa.as_deref()?;
        let captured = self.attached_names.get(&arg.expr.span.start)?;
        let whole = &captured.alternatives.iter().find(|entry| entry.particle.is_none())?.name;
        let short = whole.strip_suffix(particle)?;
        Some(ParseError { span: captured.span, message: format!(
            "E_PARTICLE_NAME_AMBIGUOUS: `{whole}` 이름이 `{short}` 이름 뒤에 `{particle}` 받는자리를 붙인 것으로도 읽힙니다. `({whole}) {callable}`처럼 이름을 소괄호로 감싸세요") })
    }

    pub(super) fn resolve_attached_arguments(
        &mut self,
        args: &mut [ArgBinding],
        call: NodeId,
        call_span: Span,
        callable: &str,
        signatures: &HashMap<String, Vec<ParamPin>>,
    ) -> Result<(), ParseError> {
        let attached: Vec<_> = args.iter().map(|arg| {
            if arg.resolved_pin.is_some() || !matches!(arg.expr.kind, ExprKind::Var(_)) {
                return None;
            }
            let captured = self.attached_names.get(&arg.expr.span.start)?;
            match &arg.josa {
                None if arg.expr.span.end == captured.span.end => Some(captured),
                Some(_) if captured.alternatives.iter().any(|candidate|
                    candidate.name_end == arg.expr.span.end && candidate.particle == arg.josa) => Some(captured),
                _ => None,
            }
        }).collect();
        let Some(first) = attached.iter().flatten().next() else { return Ok(()) };
        let ambiguous = |span| ParseError {
            span,
            message: "E_PARTICLE_NAME_AMBIGUOUS: 이름과 받는자리 경계가 둘 이상입니다. '~'로 경계를 표시하세요".into(),
        };
        let owners = self.authored_call_candidates.get(&call).into_iter().flatten()
            .filter_map(|owner| self.registered_definitions.get(owner))
            .map(|seed| self.callable_pins(seed)).collect::<Vec<_>>();
        let Some(fallback) = signatures.get(callable) else {
            // A whole-only candidate comes from the new parser admission, so
            // require an actual single-pin public builtin if there is no authored
            // signature. Unknown names must not reach the runtime on this path.
            if let Some(whole) = attached.iter().flatten().find(|word|
                word.alternatives.len() == 1 && word.alternatives[0].particle.is_none())
            {
                if !crate::stdlib::minimal_stdlib_sigs().iter().any(|sig|
                    sig.name == callable && sig.params.len() == 1)
                {
                    let span = self.authored_call_name_spans.get(&call).copied().unwrap_or(whole.span);
                    return Err(ParseError { span, message: ")".into() });
                }
            }
            // Existing product and imported calls retain their own grammar and
            // owner binder until those signatures are supplied here.
            if let Some(captured) = args.iter().zip(&attached).filter_map(|(arg, item)| arg.josa.as_ref().and(*item)).find(|item|
                item.legacy_alternatives != 1 || item.alternatives.iter().any(|a| a.particle.is_none())) {
                return Err(ambiguous(captured.span));
            }
            return Ok(());
        };
        let choices: Vec<_> = if owners.is_empty() { vec![fallback.as_slice()] } else { owners.iter().map(|pins| pins.as_ref()).collect() };
        let counts: Vec<_> = attached.iter().map(|item| item.map_or(1, |entry| entry.alternatives.len())).collect();
        let total = counts.iter().try_fold(1usize, |total, count| total.checked_mul(*count));
        let Some(total) = total.filter(|n| n.saturating_mul(choices.len()) <= 4096) else {
            return Err(ParseError { span: first.span,
                message: "E_PARTICLE_CANDIDATE_LIMIT: 받는자리 경계 후보가 너무 많습니다. '~'로 경계를 표시하세요".into() });
        };
        let mut winner = None;
        for mut index in 0..total {
            let alternatives: Vec<_> = attached.iter().zip(&counts).map(|(item, count)| {
                let chosen = item.map(|entry| &entry.alternatives[index % count]);
                index /= count;
                chosen
            }).collect();
            if choices.iter().any(|pins| fits_pins(args, &alternatives, pins, &self.attached_types)) {
                if let Some(previous) = &winner {
                    let previous: &Vec<Option<&Alternative>> = previous;
                    let index = previous.iter().zip(&alternatives).position(|(a,b)|
                        a.map(|x| x.name_end) != b.map(|x| x.name_end)).unwrap_or(0);
                    return Err(ambiguous(attached[index].unwrap_or(first).span));
                }
                winner = Some(alternatives);
            }
        }
        let Some(winner) = winner else {
            let span = first.span;
            // Keep the real binder's more precise source diagnostic, e.g. a
            // separate invalid explicit particle. A successfully bound probe
            // cannot admit a name interpretation rejected by all candidates.
            let next_id = self.nid;
            let existing_result = self.apply_defaults_to_call(&mut args.to_vec(), callable, call_span, signatures);
            self.nid = next_id;
            existing_result?;
            return Err(ParseError { span,
                message: "E_PARTICLE_NAME_UNRESOLVED: 이 호출과 씨에 맞는 이름·받는자리 경계가 없습니다".into() });
        };
        for (arg, selected) in args.iter_mut().zip(winner) {
            if let Some(entry) = selected {
                self.attached_types.arguments.insert(arg.id, entry.kind.clone());
                arg.expr.kind = ExprKind::Var(entry.name.clone());
                arg.expr.span.end = entry.name_end;
                arg.span.end = entry.name_end;
                arg.josa = entry.particle.clone();
                arg.binding_reason = if arg.josa.is_some() { BindingReason::Dictionary } else { BindingReason::Positional };
            }
        }
        Ok(())
    }
}

/// B⑤ allows decomposed kana in names. Project canonical offsets back
/// through the same adjacent mark pair; never measure the raw slice by NFC length.
fn authored_offsets(raw: &str, normalized: &str) -> HashMap<usize, usize> {
    let mut offsets = HashMap::new();
    if raw == normalized { return offsets; }
    let mut characters = raw.char_indices().peekable();
    let mut canonical_end = 0;
    while let Some((offset, ch)) = characters.next() {
        let mut raw_end = offset + ch.len_utf8();
        let composed = characters.peek().and_then(|&(_, mark)| {
            matches!(mark, '\u{3099}' | '\u{309a}').then(|| unicode_normalization::char::compose(ch, mark)).flatten()
        });
        canonical_end += composed.unwrap_or(ch).len_utf8();
        if composed.is_some() {
            let (start, mark) = characters.next().expect("checked adjacent kana mark");
            raw_end = start + mark.len_utf8();
        }
        offsets.insert(canonical_end, raw_end);
    }
    offsets
}

fn fits_pins(args: &[ArgBinding], alternatives: &[Option<&Alternative>], params: &[ParamPin], types: &AttachedTypes) -> bool {
    let mut used = vec![false; params.len()];
    let mut positional = Vec::new();
    let domain_fits = |kind: &StaticType, index: usize| {
        static_types_compatible(kind, &attached_type_ref(&params[index].type_ref))
    };
    for (arg, alternative) in args.iter().zip(alternatives) {
        let domain = alternative.map_or(StaticType::Unknown, |a| types.evaluate(&a.kind));
        let particle = alternative.map_or(arg.josa.as_deref(), |a| a.particle.as_deref());
        if arg.resolved_pin.is_none() && particle.is_none() {
            positional.push(domain);
            continue;
        }
        let mut candidates = params.iter().enumerate().filter(|(_, param)| {
            arg.resolved_pin.as_ref().is_none_or(|pin| &param.pin_name == pin)
                && particle.is_none_or(|suffix| param.josa_list.iter().any(|p| p == suffix))
        });
        let Some((index, _)) = candidates.next() else { return false };
        if candidates.next().is_some() || used[index] || !domain_fits(&domain, index) {
            return false;
        }
        used[index] = true;
    }
    let mut remaining = positional.into_iter();
    for (index, param) in params.iter().enumerate() {
        if used[index] { continue; }
        if let Some(domain) = remaining.next() {
            if !domain_fits(&domain, index) { return false; }
        } else if !param.optional && param.default_value.is_none() {
            return false;
        }
    }
    remaining.next().is_none()
}
