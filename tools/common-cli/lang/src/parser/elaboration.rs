//! Existing name and unit validation plus argument elaboration; original Parser state and method bodies retained.
use super::*;

impl Parser {
    pub(super) fn validate_seed_name_conflicts(&self, program: &CanonProgram) -> Result<(), ParseError> {
        let mut names: HashMap<String, Span> = HashMap::new();
        let mut all_names = HashMap::new();
        // 임자와 알림씨는 부르는 꼴로 가려지지 않는다. 같은 이름이 또 있으면 앞의 정의가 사라진다.
        let mut single_owner_names: HashMap<&str, bool> = HashMap::new();
        for item in &program.items {
            let TopLevelItem::SeedDef(seed) = item;
            let single = matches!(&seed.seed_kind, SeedKind::Named(kind) if matches!(kind.as_str(), "임자" | "알림씨"));
            if let Some(previous) = single_owner_names.insert(&seed.canonical_name, single) {
                if previous || single {
                    return Err(ParseError { span: seed.span, message: format!(
                        "E_SEED_DEFINITION_DUPLICATE: `{}`의 정의가 이미 있습니다. 임자와 알림씨는 같은 이름으로 두 번 적을 수 없습니다", seed.canonical_name) });
                }
            }
            if let Some(previous_product) = all_names.insert(&seed.canonical_name, seed.seed_kind.is_schema()) {
                if previous_product || seed.seed_kind.is_schema() {
                    return Err(ParseError { span: seed.span, message: format!(
                        "E_PRODUCT_DEFINITION_DUPLICATE: 정의 `{}`의 소유자가 중복되었습니다", seed.canonical_name) });
                }
            }
            if !seed.seed_kind.is_schema() {
                names.insert(seed.canonical_name.clone(), seed.span);
            }
        }
        for item in &program.items {
            let TopLevelItem::SeedDef(seed) = item;
            if seed.seed_kind.is_schema() { continue; }
            let name = &seed.canonical_name;
            if let Some(base) = name.strip_suffix("하") {
                if !base.is_empty() && names.contains_key(base) {
                    return Err(ParseError {
                        span: seed.span,
                        message: format!(
                            "E_SEED_NAME_CONFLICT_HA: '{}'{particle_2} '{}'{particle} 동시에 정의할 수 없습니다",
                            base, name,
                            particle_2 = crate::name_particle(&base, "와"),
                            particle = crate::name_particle(&name, "를")
                        ),
                    });
                }
            } else {
                let ha_name = format!("{}하", name);
                if names.contains_key(&ha_name) {
                    return Err(ParseError {
                        span: seed.span,
                        message: format!(
                            "E_SEED_NAME_CONFLICT_HA: '{}'{particle_2} '{}'{particle} 동시에 정의할 수 없습니다",
                            name, ha_name,
                            particle_2 = crate::name_particle(&name, "와"),
                            particle = crate::name_particle(&ha_name, "를")
                        ),
                    });
                }
            }
        }

        // An exact surface may be shared only when typed resolution can still
        // distinguish the definitions. Identical typed call shapes would make
        // declaration/source order an implicit winner, so reject them here.
        let mut exact_surface_owners: HashMap<(String, String), (String, Span)> = HashMap::new();
        for item in &program.items {
            let TopLevelItem::SeedDef(seed) = item;
            if seed.seed_kind.is_schema() { continue; }
            let typed_shape = format!(
                "{:?}",
                seed.params
                    .iter()
                    .map(|param| (&param.type_ref, &param.josa_list, param.optional))
                    .collect::<Vec<_>>()
            );
            for surface in seed.callable_surface_names() {
                let key = (surface.clone(), typed_shape.clone());
                if let Some((owner, _)) = exact_surface_owners.get(&key) {
                    if owner != &seed.canonical_name {
                        return Err(ParseError {
                            span: seed.span,
                            message: format!(
                                "E_CALLABLE_SURFACE_AMBIGUOUS: '{}' 표면이 '{}'{particle} '{}'에 같은 typed call shape로 등록되었습니다",
                                surface, owner, seed.canonical_name,
                                particle = crate::name_particle(&owner, "와")
                            ),
                        });
                    }
                } else {
                    exact_surface_owners.insert(key, (seed.canonical_name.clone(), seed.span));
                }
            }
        }
        Ok(())
    }

    pub(super) fn validate_seed_name_tail(&self, name: &str, span: Span) -> Result<(), ParseError> {
        let tails = ["기", "하기", "고", "하고", "면", "하면", "면서", "하면서"];
        if tails.iter().any(|tail| name.ends_with(tail)) {
            return Err(ParseError {
                span,
                message: format!("Gate0: 정의 이름에는 꼬리({})를 붙일 수 없습니다", name),
            });
        }
        Ok(())
    }

    /// The pins a call binds to. A 셈씨 with one required pin and no written
    /// particle takes `~의`; the definition itself stays as written.
    pub(super) fn callable_pins<'a>(&self, seed: &'a SeedDef) -> std::borrow::Cow<'a, [ParamPin]> {
        if let [pin] = seed.params.as_slice() {
            if self.source_epoch == SourceEpoch::V25 && matches!(seed.seed_kind, SeedKind::ValueFunc | SeedKind::Semssi)
                && pin.josa_list.is_empty() && !pin.optional && pin.default_value.is_none()
            {
                let mut pin = pin.clone();
                pin.josa_list.push("의".into());
                return vec![pin].into();
            }
        }
        seed.params.as_slice().into()
    }

    pub(super) fn apply_default_args(&mut self, program: &mut CanonProgram) -> Result<(), ParseError> {
        // Only a lexically resolved generated form of an actual niladic definition
        // becomes an invocation. Canonical function values and local bindings stay values.
        if self.source_epoch == SourceEpoch::V25 {
            let names = crate::name_resolution::resolve(program, &self.tokens);
            for usage in names.uses() {
                if let crate::name_resolution::BindingState::Unresolved(crate::name_resolution::Issue::UnknownName) = usage.state() {
                    if let Some((_, reason)) = self.discarded_call_candidates.get_mut(&usage.node()) {
                        let name = usage.spelling();
                        // The lexical table does not own engine-supplied names
                        // or the registered standard library.
                        if !matches!(name, "참" | "거짓" | "없음" | "입력키" | "프레임수")
                            && !name.contains('.')
                            && !self.registered_forms.contains_key(name)
                            && !minimal_stdlib_sigs().iter().any(|sig| sig.name == crate::stdlib::canonicalize_stdlib_alias(name))
                        {
                            *reason = DiscardedName::Unknown(name.to_owned());
                        }
                    }
                    continue;
                }
                let crate::name_resolution::BindingState::Final(key) = usage.state() else { continue; };
                let Some(owner) = names.definition(*key) else { continue; };
                if owner.kind() != crate::name_resolution::DefinitionKind::Callable { continue; }
                for item in &program.items {
                    let TopLevelItem::SeedDef(seed) = item;
                    if seed.span == owner.syntax_span() && !seed.params.is_empty()
                        && seed.seed_kind == SeedKind::Umjikssi
                    {
                        if let Some((_, hint)) = self.discarded_call_candidates.get_mut(&usage.node()) {
                            *hint = DiscardedName::MissingArguments(seed.canonical_name.clone());
                        }
                    }
                    if seed.span == owner.syntax_span() && seed.params.is_empty()
                        && seed.seed_kind == SeedKind::Umjikssi && usage.spelling() == seed.canonical_name
                    {
                        if let Some((_, hint)) = self.discarded_call_candidates.get_mut(&usage.node()) {
                            *hint = DiscardedName::BareMovement(seed.canonical_name.clone());
                        }
                    }
                    if seed.span == owner.syntax_span() && seed.params.is_empty()
                        && usage.spelling() != seed.canonical_name
                        && seed.rd714_first_call_forms().iter().any(|f| f == usage.spelling()) {
                        self.rd714_niladic_calls.insert(usage.node(), seed.canonical_name.clone());
                    }
                }
            }
            // LANG v25.156.0 §3.4: 「root와 callable 본문에 같은 규칙을 적용한다」. A hook body and
            // a `…에 대해` body are not lexically resolved above, so there the generated form is
            // matched by spelling, and only when the spelling names nothing else in the source.
            let mut taken: HashSet<String> = names.definitions().iter()
                .filter(|definition| definition.kind() != crate::name_resolution::DefinitionKind::Callable)
                .map(|definition| definition.name().to_string()).collect();
            fn written(stmts: &[Stmt], names: &mut HashSet<String>) {
                for stmt in stmts { match stmt {
                    Stmt::Mutate { target, .. } => if let ExprKind::Var(name) = &target.kind { names.insert(name.clone()); },
                    Stmt::DeclBlock { items, .. } => names.extend(items.iter().map(|item| item.name.clone())),
                    Stmt::Definition { name, .. } | Stmt::DerivedBinding { name, .. } => { names.insert(name.clone()); }
                    Stmt::If { then_body, else_body, .. } => { written(&then_body.stmts, names); if let Some(body) = else_body { written(&body.stmts, names); } }
                    Stmt::Contract { then_body, else_body, .. } => { if let Some(body) = then_body { written(&body.stmts, names); } written(&else_body.stmts, names); }
                    Stmt::Choose { branches, else_body, .. } => { for branch in branches { written(&branch.body.stmts, names); } written(&else_body.stmts, names); }
                    Stmt::SumMatch { arms, default_body, .. } => { for arm in arms { written(&arm.body.stmts, names); } if let Some(body) = default_body { written(&body.stmts, names); } }
                    Stmt::ForEach { item, body, .. } => { names.insert(item.clone()); written(&body.stmts, names); }
                    Stmt::Quantifier { variable, body, .. } => { names.insert(variable.clone()); written(&body.stmts, names); }
                    Stmt::Try { body, .. } | Stmt::Repeat { body, .. } | Stmt::While { body, .. } | Stmt::Receive { body, .. }
                        | Stmt::Guard { body, .. } | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. }
                        | Stmt::LifecycleBlock { body, .. } | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. }
                        | Stmt::Hook { body, .. } => written(&body.stmts, names),
                    _ => {}
                } }
            }
            written(&program.root_stmts, &mut taken);
            let mut owners: HashMap<String, Option<String>> = HashMap::new();
            for item in &program.items {
                let TopLevelItem::SeedDef(seed) = item;
                taken.extend(seed.params.iter().flat_map(|pin| [Some(pin.pin_name.clone()), pin.explicit_local_name.clone()]).flatten());
                if let Some(body) = &seed.body { written(&body.stmts, &mut taken); }
                for form in seed.rd714_first_call_forms() {
                    if form == seed.canonical_name { continue; }
                    // Two definitions behind one form (an overload family) keep their own resolution.
                    let niladic = seed.params.is_empty().then(|| seed.canonical_name.clone());
                    owners.entry(form).and_modify(|owner| *owner = None).or_insert(niladic);
                }
            }
            // The lexical walk can omit bare names in hooks and iteration bodies.
            // Keep the same refusal, but explain a missing name instead of suggesting output.
            for (span, reason) in self.discarded_call_candidates.values_mut() {
                if self.j1_executable_type_roles || !matches!(reason, DiscardedName::Unused) { continue; }
                let Some(name) = self.source.get(span.start..span.end) else { continue; };
                if taken.contains(name) || owners.contains_key(name)
                    || program.items.iter().any(|item| {
                        let TopLevelItem::SeedDef(seed) = item;
                        seed.callable_surface_names().iter().any(|surface| surface == name)
                    })
                { continue; }
                if matches!(name, "시작하기" | "넘어가기") {
                    *reason = DiscardedName::MissingName(name.to_owned());
                    continue;
                }
                if matches!(name, "참" | "거짓" | "없음" | "입력키" | "프레임수")
                    || name.contains('.') || self.registered_forms.contains_key(name)
                    || minimal_stdlib_sigs().iter().any(|sig| sig.name == crate::stdlib::canonicalize_stdlib_alias(name))
                { continue; }
                *reason = DiscardedName::MissingName(name.to_owned());
            }
            self.owner_scope_niladic_forms = owners.into_iter()
                .filter_map(|(form, owner)| Some((form, owner?))).filter(|(form, _)| !taken.contains(form)).collect();
        }
        let mut signatures = HashMap::new();
        for item in &program.items {
            let TopLevelItem::SeedDef(seed) = item;
            if seed.callable_surface_names().iter().any(|name|
                crate::bytes::BytesConversion::from_registered_surface(name).is_some()) {
                return Err(ParseError { span: seed.span,
                    message: "E_BYTES_ARGUMENT_BINDING: UTF-8 변환의 기존 정의 정체를 다시 선언할 수 없습니다".into() });
            }
            if seed.seed_kind == SeedKind::Product {
                self.product_definitions.insert(seed.canonical_name.clone(), (seed.id, seed.params.clone()));
                continue;
            }
            if matches!(seed.seed_kind, SeedKind::Schema(_)) {
                let SeedKind::Schema(category)=seed.seed_kind else {unreachable!()};
                self.schema_categories.insert(seed.canonical_name.clone(),category);
                self.product_definitions.insert(seed.canonical_name.clone(),(seed.id,seed.params.clone()));
                continue;
            }
            let params = self.callable_pins(seed);
            let acts = !matches!(seed.seed_kind, SeedKind::ValueFunc | SeedKind::Semssi);
            for surface in seed.callable_surface_names() {
                if acts { self.acting_callables.insert(surface.clone()); }
                signatures.insert(surface, params.to_vec());
            }
        }
        self.bind_static_algebra_calls(program)?;
        let mut known_seeds: HashSet<String> = signatures.keys().cloned().collect();
        for sig in minimal_stdlib_sigs() {
            known_seeds.insert(sig.name.to_string());
        }
        self.collect_attached_call_owners(program, &known_seeds);

        for item in &mut program.items {
            match item {
                TopLevelItem::SeedDef(seed) => {
                    if let Some(body) = &mut seed.body {
                        self.apply_defaults_in_body(body, &signatures, &known_seeds)?;
                    }
                }
            }
        }
        self.apply_defaults_in_stmts(&mut program.root_stmts, &signatures, &known_seeds)?;
        // An unbound spelling or a value shadowing a callable remains a
        // discarded expression. Also reject candidates in any unvisited body.
        if let Some((span, reason)) = self.discarded_call_candidates.values().min_by_key(|(span, _)| span.start) {
            let message = match reason {
                DiscardedName::Unused => return Err(self.unused_expression_error(*span)),
                DiscardedName::Unknown(name) if name == "그침" =>
                    "E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: 그침 (되풀이를 끝내는 말은 멈추기로 바뀌었습니다. 되풀이 안에서 `멈추기.`를 쓰세요.)".to_owned(),
                DiscardedName::Unknown(name) => format!("E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: {name}"),
                DiscardedName::MissingName(name) if matches!(name.as_str(), "시작하기" | "넘어가기") =>
                    format!("E_UNUSED_EXPRESSION: 정의되지 않은 이름입니다: {name}. 이 글에서 쓸 수 있는 이름인지 확인하세요."),
                DiscardedName::MissingName(name) =>
                    format!("E_UNUSED_EXPRESSION: 정의되지 않은 이름입니다: {name}. 먼저 이름에 값을 담거나 이름을 확인하세요."),
                DiscardedName::MissingArguments(name) if self.j1_executable_type_roles =>
                    format!("E_UNUSED_EXPRESSION: 手続き「{name}」を呼ぶには引数を指定してください。"),
                DiscardedName::MissingArguments(name) =>
                    format!("E_UNUSED_EXPRESSION: 움직씨 `{name}`{particle} 부르려면 받는자리에 값을 넣으세요. 예를 들어 `(값) {name}.`처럼 적으세요.",
                        particle = crate::name_particle(&name, "를")),
                DiscardedName::BareMovement(name) if self.j1_executable_type_roles =>
                    format!("E_UNUSED_EXPRESSION: 手続きを呼ぶには「() {name}.」と書いてください。"),
                DiscardedName::BareMovement(name) =>
                    format!("E_UNUSED_EXPRESSION: 움직씨를 부르려면 `() {name}.`처럼 적으세요."),
            };
            return Err(ParseError { span: *span, message });
        }
        self.bind_static_structure_calls(program)?;
        Ok(())
    }

    // Resolve the admitted static entry only in named root definitions, after
    // ordinary call resolution. Actual authored definitions always win; there
    // is no fallback from a shadow to the admitted helper and no fake NodeId.
    fn bind_static_structure_calls(&mut self, program: &CanonProgram) -> Result<(), ParseError> {
        let contract = StaticStructureContract::ExplicitUnaryIdentityV1;
        let surface = contract.authored_surface();
        let declared = |name: &str| program.items.iter().any(|TopLevelItem::SeedDef(seed)|
            seed.callable_surface_names().iter().any(|n| n == name))
            || program.root_stmts.iter().any(|stmt| match stmt {
                Stmt::Definition { name: n, .. } | Stmt::DerivedBinding { name: n, .. } => n == name,
                Stmt::Mutate { target, .. } => matches!(&target.kind, ExprKind::Var(n) if n == name),
                _ => false,
            });
        for stmt in &program.root_stmts {
            let Stmt::Definition { value, reaction: None, .. } = stmt else { continue };
            let ExprKind::Call { func, args } = &value.kind else { continue };
            let coordinate = StaticStructureContract::FixedCoordinateCompositionV1;
            if func == coordinate.authored_surface() && declared(func) {
                return Err(ParseError { span: value.span,
                    message: "E_PROOF_CALL_SHADOWED: 좌표 도우미가 동명 선언에 가려졌습니다".into() });
            }
            if func == coordinate.authored_surface() && !declared(func)
                && !self.authored_call_candidates.contains_key(&value.id) {
                let fail = |span, message: &str| ParseError { span, message: message.into() };
                let mut fields = HashMap::new();
                for arg in args {
                    let pin = arg.resolved_pin.as_deref().ok_or_else(|| fail(arg.span,
                        "E_PROOF_STRUCTURE_DESCRIPTOR: 회전·이동·합성·입력 받는자리를 명시하세요"))?;
                    if arg.josa.is_some() || !["회전", "이동", "합성", "입력"].contains(&pin)
                        || fields.insert(pin, &arg.expr).is_some() {
                        return Err(fail(arg.span, "E_PROOF_STRUCTURE_DESCRIPTOR: 좌표 받는자리가 중복되거나 지원되지 않습니다"));
                    }
                }
                if fields.len() != 4 { return Err(fail(value.span,
                    "E_PROOF_STRUCTURE_DESCRIPTOR: 좌표의 네 필수 받는자리가 필요합니다")); }
                let mut definitions = Vec::new();
                for pin in ["회전", "이동", "합성"] {
                    let expr = fields[pin];
                    let ExprKind::Var(name) = &expr.kind else { return Err(fail(expr.span,
                        "E_PROOF_STRUCTURE_MEMBER: 명시된 실제 정의 참조가 필요합니다")); };
                    if program.root_stmts.iter().any(|s| match s {
                        Stmt::Definition { name: n, .. } | Stmt::DerivedBinding { name: n, .. } => n == name,
                        Stmt::Mutate { target, .. } => matches!(&target.kind, ExprKind::Var(n) if n == name),
                        _ => false,
                    }) { return Err(fail(expr.span, "E_PROOF_STRUCTURE_MEMBER: 좌표 연산 정의가 가려졌습니다")); }
                    let selected: Vec<_> = program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)|
                        (seed.canonical_name == *name && seed.span.end < value.span.start).then_some(seed)).collect();
                    let [definition] = selected.as_slice() else { return Err(fail(expr.span,
                        "E_PROOF_STRUCTURE_MEMBER: 앞서 선언한 유일한 좌표 정의가 필요합니다")); };
                    definitions.push((*definition).clone());
                }
                self.static_structure_calls.insert(value.id, StaticStructureBinding {
                    contract: coordinate,
                    domain: TypeRef::Tuple(vec![TypeRef::Named("바른수".into()); 2]),
                    operation: definitions[0].clone(), domain_origin: fields["입력"].clone(),
                    operation_origin: fields["회전"].clone(),
                    coordinate: Some(StaticCoordinateBinding {
                        translation: definitions[1].clone(), composition: definitions[2].clone(),
                        input: fields["입력"].clone(),
                    }),
                });
                continue;
            }
            if func != surface || declared(surface)
                || self.authored_call_candidates.contains_key(&value.id) { continue; }
            let fail = |span, message: &str| ParseError { span, message: message.into() };
            let mut pins = HashMap::new();
            for arg in args {
                let pin = arg.resolved_pin.as_deref().ok_or_else(|| fail(arg.span,
                    "E_PROOF_STRUCTURE_DESCRIPTOR: 바탕씨·연산 받는자리를 명시하세요"))?;
                if arg.josa.is_some() || !matches!(pin, "바탕씨" | "연산") || pins.insert(pin, &arg.expr).is_some() {
                    // ArgBinding.span covers the value, not the authored label.
                    // Reuse lexer provenance for the immediately preceding
                    // fixed-pin label; never derive offsets from UTF-16 text.
                    let label_span = self.tokens.windows(2).rev().find(|pair|
                        pair[0].raw == pin && matches!(pair[1].kind, TokenKind::Equals)
                        && pair[0].span.start >= value.span.start
                        && pair[1].span.end <= arg.expr.span.start)
                        .map(|pair| Span::new(pair[0].span.start, pair[0].span.end)).unwrap_or(arg.span);
                    return Err(fail(label_span, "E_PROOF_STRUCTURE_DESCRIPTOR: 중복되거나 지원하지 않는 정적 받는자리입니다"));
                }
            }
            if pins.len() != 2 { return Err(fail(value.span,
                "E_PROOF_STRUCTURE_DESCRIPTOR: 바탕씨·연산 두 필수 받는자리가 필요합니다")); }
            let domain = pins["바탕씨"];
            if !matches!(&domain.kind, ExprKind::Var(n) if n == "바른수") || declared("바른수") {
                return Err(fail(domain.span, "E_PROOF_STRUCTURE_TYPE: 가려지지 않은 기본 바른수 참조가 필요합니다"));
            }
            let operation = pins["연산"];
            let ExprKind::Var(name) = &operation.kind else { return Err(fail(operation.span,
                "E_PROOF_STRUCTURE_MEMBER: 실제 정적 연산 정의 참조가 필요합니다")); };
            if program.root_stmts.iter().any(|s| match s {
                Stmt::Definition { name: n, .. } | Stmt::DerivedBinding { name: n, .. } => n == name,
                Stmt::Mutate { target, .. } => matches!(&target.kind, ExprKind::Var(n) if n == name),
                _ => false,
            }) { return Err(fail(operation.span, "E_PROOF_STRUCTURE_MEMBER: 연산 정의가 다른 결속에 가려졌습니다")); }
            let definitions: Vec<_> = program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)|
                (seed.canonical_name == *name && seed.span.end < value.span.start).then_some(seed)).collect();
            let [definition] = definitions.as_slice() else { return Err(fail(operation.span,
                "E_PROOF_STRUCTURE_MEMBER: 앞서 선언한 유일한 연산 정의가 필요합니다")); };
            self.static_structure_calls.insert(value.id, StaticStructureBinding {
                contract, domain: TypeRef::Named("바른수".into()), operation: (*definition).clone(),
                domain_origin: domain.clone(), operation_origin: operation.clone(),
                coordinate: None,
            });
        }
        Ok(())
    }

    pub(super) fn validate_units(&self, program: &CanonProgram) -> Result<(), ParseError> {
        for item in &program.items {
            let TopLevelItem::SeedDef(seed) = item;
            if let Some(body) = &seed.body {
                self.validate_body_units(body)?;
            }
        }
        for stmt in &program.root_stmts {
            self.validate_stmt_units(stmt)?;
        }
        Ok(())
    }

    pub(super) fn validate_body_units(&self, body: &Body) -> Result<(), ParseError> {
        for stmt in &body.stmts {
            self.validate_stmt_units(stmt)?;
        }
        Ok(())
    }

    pub(super) fn validate_stmt_units(&self, stmt: &Stmt) -> Result<(), ParseError> {
        match stmt {
            Stmt::SumDefinition { .. } => Ok(()),
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                self.infer_expr_dim(subject)?;
                for arm in arms { self.validate_body_units(&arm.body)?; }
                if let Some(body) = default_body { self.validate_body_units(body)?; }
                Ok(())
            }
            Stmt::DeclBlock { items, .. } => {
                for item in items {
                    if let Some(value) = &item.value {
                        self.infer_expr_dim(value)?;
                    }
                }
                Ok(())
            }
            Stmt::ResultFlow {
                producer,
                destination,
                ..
            } => {
                self.infer_expr_dim(producer)?;
                self.infer_expr_dim(destination)?;
                Ok(())
            }
            Stmt::Definition { value, .. } | Stmt::DerivedBinding {value,..} => {
                self.infer_expr_dim(value)?;
                Ok(())
            }
            Stmt::Mutate { target, value, .. } => {
                let target_dim = self.infer_expr_dim(target)?;
                let value_dim = self.infer_expr_dim(value)?;
                if let (DimState::Known(left), DimState::Known(right)) = (target_dim, value_dim) {
                    if left != right {
                        return Err(self.unit_mismatch_error(value.span, left, right));
                    }
                }
                Ok(())
            }
            Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
                self.infer_expr_dim(expr)?;
                Ok(())
            }
            Stmt::Receive {
                condition, body, ..
            } => {
                if let Some(condition) = condition {
                    self.infer_expr_dim(condition)?;
                }
                self.validate_body_units(body)
            }
            Stmt::Send {
                sender,
                payload,
                receiver,
                ..
            } => {
                if let Some(sender) = sender {
                    self.infer_expr_dim(sender)?;
                }
                self.infer_expr_dim(payload)?;
                self.infer_expr_dim(receiver)?;
                Ok(())
            }
            Stmt::Return { value, .. } => {
                self.infer_expr_dim(value)?;
                Ok(())
            }
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.infer_expr_dim(condition)?;
                self.validate_body_units(then_body)?;
                if let Some(body) = else_body {
                    self.validate_body_units(body)?;
                }
                Ok(())
            }
            Stmt::Try { action, body, .. } => {
                self.infer_expr_dim(action)?;
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => {
                for branch in branches {
                    self.infer_expr_dim(&branch.condition)?;
                    self.validate_body_units(&branch.body)?;
                }
                self.validate_body_units(else_body)?;
                Ok(())
            }
            Stmt::Repeat { body, .. } => {
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::RequiredBlock { body, recovery, .. } => {
                self.validate_body_units(body)?;
                if let Some(recovery) = recovery { self.validate_body_units(recovery)?; }
                Ok(())
            }
            Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => {
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::Hook { body, .. } => {
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::HookWhenBecomes {
                condition, body, ..
            }
            | Stmt::HookWhile {
                condition, body, ..
            } => {
                self.infer_expr_dim(condition)?;
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::While {
                condition, body, ..
            } => {
                self.infer_expr_dim(condition)?;
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::ForEach { iterable, body, .. } => {
                self.infer_expr_dim(iterable)?;
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::Quantifier { body, .. } => {
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => Ok(()),
            Stmt::Contract {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.infer_expr_dim(condition)?;
                if let Some(body) = then_body {
                    self.validate_body_units(body)?;
                }
                self.validate_body_units(else_body)?;
                Ok(())
            }
            Stmt::Guard {
                condition, body, ..
            } => {
                self.infer_expr_dim(condition)?;
                self.validate_body_units(body)?;
                Ok(())
            }
            Stmt::MetaBlock { .. } => Ok(()),
            Stmt::PublicObservation { fields, .. } => {
                for field in fields {
                    self.infer_expr_dim(&field.value)?;
                }
                Ok(())
            }
            Stmt::Pragma { .. } => Ok(()),
        }
    }

    pub(super) fn infer_expr_dim(&self, expr: &Expr) -> Result<DimState, ParseError> {
        if let Some(operand) = expr.source_negated_operand() {
            return self.infer_expr_dim(operand);
        }
        match &expr.kind {
            ExprKind::MathematicalSet(_) => Ok(DimState::Unknown),
            ExprKind::SumBranchValue { payload, .. } => {
                for payload in payload { self.infer_expr_dim(&payload.value)?; }
                Ok(DimState::Unknown)
            }
            ExprKind::ProductConstruction { fields, .. } => {
                for field in fields { self.infer_expr_dim(&field.expr)?; }
                Ok(DimState::Unknown)
            }
            ExprKind::Tensor(value) => {
                self.infer_expr_dim(value.input())?;
                Ok(DimState::Unknown)
            }
            ExprKind::MultiAxisSelection(value) => {
                for child in value.children() { self.infer_expr_dim(child)?; }
                Ok(DimState::Unknown)
            }
            ExprKind::Literal(lit) => match lit {
                Literal::Int(_) | Literal::Fixed64(_) | Literal::ExactDecimal { .. } | Literal::ExactInteger { .. } => Ok(DimState::Known(UnitDim::NONE)),
                Literal::Binary64 { value, .. } => Ok(DimState::Known(value.dim())),
                _ => Ok(DimState::Unknown),
            },
            ExprKind::Var(_) => Ok(DimState::Unknown),
            ExprKind::FieldAccess { target, .. } => {
                self.infer_expr_dim(target)?;
                Ok(DimState::Unknown)
            }
            ExprKind::Call { args, .. } => {
                for arg in args {
                    self.infer_expr_dim(&arg.expr)?;
                }
                Ok(DimState::Unknown)
            }
            ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => {
                for element in elements {
                    self.infer_expr_dim(element)?;
                }
                Ok(DimState::Unknown)
            }
            ExprKind::SelectionPlace { target, index } => {
                self.infer_expr_dim(target)?;
                self.infer_expr_dim(index)?;
                Ok(DimState::Unknown)
            }
            ExprKind::FunctionBlock{statements,result}=>{self.validate_body_units(statements)?;self.infer_expr_dim(result)},
            ExprKind::Thunk(body) => {
                self.validate_body_units(body)?;
                Ok(DimState::Unknown)
            }
            ExprKind::Eval { thunk, mode } => {
                self.infer_expr_dim(thunk)?;
                if matches!(mode, ThunkEvalMode::Bool | ThunkEvalMode::Not) {
                    Ok(DimState::Known(UnitDim::NONE))
                } else {
                    Ok(DimState::Unknown)
                }
            }
            ExprKind::Pipe { stages } => {
                for stage in stages {
                    self.infer_expr_dim(stage)?;
                }
                Ok(DimState::Unknown)
            }
            ExprKind::FlowValue => Ok(DimState::Unknown),
            ExprKind::Pack { fields } => {
                for (_, value) in fields {
                    self.infer_expr_dim(value)?;
                }
                Ok(DimState::Unknown)
            }
            ExprKind::Assertion(_) => Ok(DimState::Unknown),
            ExprKind::Formula(_) => Ok(DimState::Unknown),
            ExprKind::Template(_) => Ok(DimState::Unknown),
            ExprKind::StateMachineSpec(_) | ExprKind::StateMachine(_) => Ok(DimState::Unknown),
            ExprKind::TemplateRender { inject, .. } => {
                for (_, value) in inject {
                    self.infer_expr_dim(value)?;
                }
                Ok(DimState::Unknown)
            }
            ExprKind::FormulaEval { inject, .. } => {
                for (_, value) in inject {
                    self.infer_expr_dim(value)?;
                }
                Ok(DimState::Unknown)
            }
            ExprKind::SeedLiteral { body, .. } => {
                self.infer_expr_dim(body)?;
                Ok(DimState::Unknown)
            }
            ExprKind::Nuance { expr, .. } => self.infer_expr_dim(expr),
            ExprKind::Suffix { value, at } => match at {
                AtSuffix::Unit(unit) => {
                    let base_dim = self.infer_expr_dim(value)?;
                    let Some(unit_dim) = ddonirang_core::units::unit_literal_dim(unit) else {
                        return Ok(DimState::Unknown);
                    };
                    if let DimState::Known(dim) = base_dim {
                        if dim != UnitDim::NONE && dim != unit_dim {
                            return Err(self.unit_mismatch_error(expr.span, dim, unit_dim));
                        }
                    }
                    Ok(DimState::Known(unit_dim))
                }
                AtSuffix::Asset(_) => {
                    self.infer_expr_dim(value)?;
                    Ok(DimState::Unknown)
                }
            },
            ExprKind::Choice { condition, then_value, else_value } => { self.infer_expr_dim(condition)?; let then_dim = self.infer_expr_dim(then_value)?; let else_dim = self.infer_expr_dim(else_value)?; self.combine_add_sub(expr.span, then_dim, else_dim) }
            ExprKind::Infix { left, op, right } => {
                let left_dim = self.infer_expr_dim(left)?;
                let right_dim = self.infer_expr_dim(right)?;
                match op.as_str() {
                    "+" | "-" | "%" => self.combine_add_sub(expr.span, left_dim, right_dim),
                    "*" => self.combine_mul(expr.span, left_dim, right_dim),
                    "/" => self.combine_div(expr.span, left_dim, right_dim),
                    "=:=" => Ok(DimState::Unknown),
                    "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                        if let (DimState::Known(left), DimState::Known(right)) =
                            (left_dim, right_dim)
                        {
                            if left != right {
                                return Err(self.unit_mismatch_error(expr.span, left, right));
                            }
                        }
                        Ok(DimState::Known(UnitDim::NONE))
                    }
                    _ => Ok(DimState::Unknown),
                }
            }
        }
    }

    pub(super) fn combine_add_sub(
        &self,
        span: Span,
        left_dim: DimState,
        right_dim: DimState,
    ) -> Result<DimState, ParseError> {
        if let (DimState::Known(left), DimState::Known(right)) = (left_dim, right_dim) {
            if left != right {
                return Err(self.unit_mismatch_error(span, left, right));
            }
            return Ok(DimState::Known(left));
        }
        Ok(DimState::Unknown)
    }

    pub(super) fn combine_mul(
        &self,
        _span: Span,
        left_dim: DimState,
        right_dim: DimState,
    ) -> Result<DimState, ParseError> {
        if let (DimState::Known(left), DimState::Known(right)) = (left_dim, right_dim) {
            return Ok(DimState::Known(left.add(right)));
        }
        Ok(DimState::Unknown)
    }

    pub(super) fn combine_div(
        &self,
        _span: Span,
        left_dim: DimState,
        right_dim: DimState,
    ) -> Result<DimState, ParseError> {
        if let (DimState::Known(left), DimState::Known(right)) = (left_dim, right_dim) {
            return Ok(DimState::Known(left.sub(right)));
        }
        Ok(DimState::Unknown)
    }

    pub(super) fn unit_mismatch_error(&self, span: Span, left: UnitDim, right: UnitDim) -> ParseError {
        ParseError {
            span,
            message: format!(
                "E_UNIT_MISMATCH: 단위 차원이 다릅니다: {} vs {}",
                left.format(),
                right.format()
            ),
        }
    }

    pub(super) fn apply_defaults_in_body(
        &mut self,
        body: &mut Body,
        signatures: &HashMap<String, Vec<ParamPin>>,
        known_seeds: &HashSet<String>,
    ) -> Result<(), ParseError> {
        self.apply_defaults_in_stmts(&mut body.stmts, signatures, known_seeds)
    }

    pub(super) fn apply_defaults_in_stmts(
        &mut self,
        stmts: &mut [Stmt],
        signatures: &HashMap<String, Vec<ParamPin>>,
        known_seeds: &HashSet<String>,
    ) -> Result<(), ParseError> {
        for stmt in stmts {
            match stmt {
                Stmt::SumDefinition { .. } => {}
                Stmt::SumMatch { subject, arms, default_body, .. } => {
                    self.apply_defaults_in_expr(subject, signatures, known_seeds)?;
                    for arm in arms { self.apply_defaults_in_body(&mut arm.body, signatures, known_seeds)?; }
                    if let Some(body) = default_body { self.apply_defaults_in_body(body, signatures, known_seeds)?; }
                }
                Stmt::DeclBlock { items, .. } => {
                    for item in items {
                        if let Some(value) = &mut item.value {
                            self.apply_defaults_in_expr(value, signatures, known_seeds)?;
                        }
                    }
                }
                Stmt::Definition { value, .. } | Stmt::DerivedBinding {value,..} => {
                    self.apply_defaults_in_expr(value, signatures, known_seeds)?;
                }
                Stmt::Mutate { target, value, .. } => {
                    self.apply_defaults_in_expr(target, signatures, known_seeds)?;
                    self.apply_defaults_in_expr(value, signatures, known_seeds)?;
                }
                Stmt::ResultFlow {
                    producer,
                    destination,
                    ..
                } => {
                    self.apply_defaults_in_expr(producer, signatures, known_seeds)?;
                    self.apply_defaults_in_expr(destination, signatures, known_seeds)?;
                }
                Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
                    self.apply_defaults_in_expr(expr, signatures, known_seeds)?
                }
                Stmt::Receive {
                    condition, body, ..
                } => {
                    if let Some(condition) = condition {
                        self.apply_defaults_in_expr(condition, signatures, known_seeds)?;
                    }
                    self.apply_defaults_in_body(body, signatures, known_seeds)?;
                }
                Stmt::Send {
                    sender,
                    payload,
                    receiver,
                    ..
                } => {
                    if let Some(sender) = sender {
                        self.apply_defaults_in_expr(sender, signatures, known_seeds)?;
                    }
                    self.apply_defaults_in_expr(payload, signatures, known_seeds)?;
                    self.apply_defaults_in_expr(receiver, signatures, known_seeds)?;
                }
                Stmt::Return { value, .. } => {
                    self.apply_defaults_in_expr(value, signatures, known_seeds)?
                }
                Stmt::If {
                    condition,
                    then_body,
                    else_body,
                    ..
                } => {
                    self.apply_defaults_in_expr(condition, signatures, known_seeds)?;
                    self.apply_defaults_in_body(then_body, signatures, known_seeds)?;
                    if let Some(body) = else_body {
                        self.apply_defaults_in_body(body, signatures, known_seeds)?;
                    }
                }
                Stmt::Try { action, body, .. } => {
                    self.apply_defaults_in_expr(action, signatures, known_seeds)?;
                    self.apply_defaults_in_body(body, signatures, known_seeds)?;
                }
                Stmt::Choose {
                    branches,
                    else_body,
                    ..
                } => {
                    for branch in branches.iter_mut() {
                        self.apply_defaults_in_expr(
                            &mut branch.condition,
                            signatures,
                            known_seeds,
                        )?;
                        self.apply_defaults_in_body(&mut branch.body, signatures, known_seeds)?;
                    }
                    self.apply_defaults_in_body(else_body, signatures, known_seeds)?;
                }
                Stmt::Repeat { body, .. } => {
                    self.apply_defaults_in_body(body, signatures, known_seeds)?;
                }
                Stmt::RequiredBlock { body, recovery, .. } => {
                    self.apply_defaults_in_body(body, signatures, known_seeds)?;
                    if let Some(recovery) = recovery {
                        self.apply_defaults_in_body(recovery, signatures, known_seeds)?;
                    }
                }
                Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => {
                    self.apply_defaults_in_body(body, signatures, known_seeds)?;
                }
                Stmt::Hook { body, .. } => {
                    self.owner_scope_depth += 1;
                    let result = self.apply_defaults_in_body(body, signatures, known_seeds);
                    self.owner_scope_depth -= 1;
                    result?;
                }
                Stmt::HookWhenBecomes {
                    condition, body, ..
                }
                | Stmt::HookWhile {
                    condition, body, ..
                } => {
                    self.owner_scope_depth += 1;
                    let result = self.apply_defaults_in_expr(condition, signatures, known_seeds)
                        .and_then(|()| self.apply_defaults_in_body(body, signatures, known_seeds));
                    self.owner_scope_depth -= 1;
                    result?;
                }
                Stmt::While {
                    condition, body, ..
                } => {
                    self.apply_defaults_in_expr(condition, signatures, known_seeds)?;
                    self.apply_defaults_in_body(body, signatures, known_seeds)?;
                }
                Stmt::ForEach {
                    id,
                    item,
                    item_type,
                    iterable,
                    body,
                    ..
                } => {
                    let item_span = iterable.span;
                    self.apply_defaults_in_expr(iterable, signatures, known_seeds)?;
                    self.owner_scope_depth += 1;
                    let result = if self.natural_foreach_ids.contains(id) {
                        self.current_item_stack.push((
                            item.clone(),
                            item_type.clone().unwrap_or(TypeRef::Infer),
                            item_span,
                        ));
                        let result = self.apply_defaults_in_body(body, signatures, known_seeds);
                        self.current_item_stack.pop();
                        result
                    } else {
                        self.apply_defaults_in_body(body, signatures, known_seeds)
                    };
                    self.owner_scope_depth -= 1;
                    result?;
                }
                Stmt::Quantifier { body, .. } => {
                    self.apply_defaults_in_body(body, signatures, known_seeds)?;
                }
                Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
                Stmt::Contract {
                    condition,
                    then_body,
                    else_body,
                    ..
                } => {
                    self.apply_defaults_in_expr(condition, signatures, known_seeds)?;
                    if let Some(body) = then_body {
                        self.apply_defaults_in_body(body, signatures, known_seeds)?;
                    }
                    self.apply_defaults_in_body(else_body, signatures, known_seeds)?;
                }
                Stmt::Guard {
                    condition, body, ..
                } => {
                    self.apply_defaults_in_expr(condition, signatures, known_seeds)?;
                    self.apply_defaults_in_body(body, signatures, known_seeds)?;
                }
                Stmt::MetaBlock { .. } => {}
                Stmt::PublicObservation { fields, .. } => {
                    for field in fields {
                        self.apply_defaults_in_expr(&mut field.value, signatures, known_seeds)?;
                    }
                }
                Stmt::Pragma { .. } => {}
            }
        }
        Ok(())
    }

    pub(super) fn apply_defaults_in_expr(
        &mut self,
        expr: &mut Expr,
        signatures: &HashMap<String, Vec<ParamPin>>,
        known_seeds: &HashSet<String>,
    ) -> Result<(), ParseError> {
        if matches!(expr.kind, ExprKind::Var(_)) {
            if let Some(canonical) = self.rd714_niladic_calls.get(&expr.id) {
                expr.kind = ExprKind::Call { func: canonical.clone(), args: Vec::new() };
            } else if self.owner_scope_depth > 0 {
                if let ExprKind::Var(name) = &expr.kind {
                    if let Some(canonical) = self.owner_scope_niladic_forms.get(name) {
                        expr.kind = ExprKind::Call { func: canonical.clone(), args: Vec::new() };
                    }
                }
            }
        }
        if matches!(&expr.kind, ExprKind::Call { args, .. } if args.is_empty()) {
            self.discarded_call_candidates.remove(&expr.id);
        }
        match &mut expr.kind {
            ExprKind::SumBranchValue {payload,..} => {
                for value in payload {self.apply_defaults_in_expr(&mut value.value,signatures,known_seeds)?;}
            }
            ExprKind::Call { args, func } => {
                self.authored_argument_order.entry(expr.id).or_insert_with(||args.iter().map(|arg|arg.id).collect());
                for arg in args.iter_mut() {
                    self.apply_defaults_in_expr(&mut arg.expr, signatures, known_seeds)?;
                }
                if self.j1_executable_type_roles && signatures.contains_key(func.as_str()) && args.len() == 1 {
                    if let Some(row) = crate::j1_basic_registration::j1_basic_callable(func, args) {
                        if row.pins.len() == 1 || crate::j1_basic_registration::j1_basic_has_optional_tail(row) {
                            self.j1_basic_overload_targets.insert(expr.id, row.original);
                        }
                    }
                }
                if self.j1_executable_type_roles && !signatures.contains_key(func.as_str())
                    && crate::j1_basic_registration::has_j1_basic_callable(func) {
                        let span = self.authored_call_name_spans.get(&expr.id).copied().unwrap_or(expr.span);
                        let row = crate::j1_basic_registration::j1_basic_callable(func, args).ok_or_else(|| ParseError {
                            span, message: "E_MULTILANG_CALL_OWNER_CONFLICT: 引数名を明示して呼び出し先を指定してください".into(),
                        })?;
                        if signatures.contains_key(row.original)
                            || signatures.contains_key(crate::stdlib::canonicalize_stdlib_alias(row.original)) {
                            return Err(ParseError { span, message: "E_MULTILANG_CALL_OWNER_CONFLICT: 呼び出し先が重複しています".into() });
                        }
                        crate::canonicalizer::project_j1_basic_call(row, func, args, expr.span)?;
                }
                if self.static_algebra_calls.contains_key(&expr.id) { return Ok(()); }
                if let Some((definition, schema)) = self.product_definitions.get(func) {
                    let category=self.schema_categories.get(func).copied();
                    if category.is_some()&&!self.schema_construction_nodes.contains(&expr.id) {
                        return Err(ParseError{span:expr.span,message:"E_SCHEMA_CONSTRUCTION_SURFACE: 이름씨의 값을 만들 때는 '(성분=값)인 이름'으로 쓰세요".into()});
                    }
                    let mut seen = HashSet::new();
                    for arg in args.iter() {
                        let pin = arg.resolved_pin.as_ref().ok_or_else(|| ParseError {
                            span: arg.span, message: "E_PRODUCT_NAMED_FIELD_REQUIRED: 틀의 칸마다 이름과 값을 적으세요. 값을 넣을 때는 `:` 대신 `=`를 씁니다. 예: `(이름=\"하늘\", 금액=3)인 장부`".into()
                        })?;
                        if arg.josa.is_some() || !schema.iter().any(|field| field.pin_name == *pin) {
                            return Err(ParseError { span: arg.span, message:
                                format!("E_PRODUCT_FIELD_UNKNOWN: `{func}`의 필드 `{pin}`{particle} 아닙니다",
                                    particle = crate::name_particle(&pin, "가")) });
                        }
                        if !seen.insert(pin) {
                            return Err(ParseError { span: arg.span, message:
                                format!("E_PRODUCT_FIELD_DUPLICATE: 필드 `{pin}`{particle} 중복되었습니다",
                                    particle = crate::name_particle(&pin, "가")) });
                        }
                        let expected = &schema.iter().find(|field| field.pin_name == *pin).unwrap().type_ref;
                        let literal = match &arg.expr.kind {
                            ExprKind::Literal(Literal::Int(value)) => i32::try_from(*value).ok()
                                .map(|value| crate::runtime::Value::Fixed64(Fixed64::from_i32(value))),
                            ExprKind::Literal(Literal::Fixed64(value)) => Some(crate::runtime::Value::Fixed64(*value)),
                            ExprKind::Literal(Literal::String(value) | Literal::Atom(value)) => Some(crate::runtime::Value::String(value.clone())),
                            ExprKind::Literal(Literal::Bool(value)) => Some(crate::runtime::Value::Bool(*value)),
                            ExprKind::Literal(Literal::None) => Some(crate::runtime::Value::None),
                            _ => None,
                        };
                        if let Some(literal) = literal {
                            if let Err(detail) = crate::runtime::check_value_type(&literal, expected) {
                                return Err(ParseError { span: arg.expr.span, message: format!(
                                    "E_RUNTIME_TYPE_MISMATCH: 필드={pin} 기대={} 실제={}", detail.expected, detail.actual) });
                            }
                        }
                    }
                    if seen.len() != schema.len() {
                        let missing = schema.iter()
                            .filter(|field| !seen.contains(&field.pin_name))
                            .map(|field| field.pin_name.as_str())
                            .collect::<Vec<_>>().join(", ");
                        return Err(ParseError { span: expr.span, message:
                            format!("E_PRODUCT_FIELD_MISSING: `{func}`에서 빠진 칸: {missing}. 빠진 칸에도 `이름=값`을 적으세요.") });
                    }
                    // Retain authored value evaluation order. Record identity
                    // is owned by the schema, never declaration/source order.
                    expr.kind = ExprKind::ProductConstruction {
                        owner: func.clone(), definition: *definition, category, fields: args.clone(),
                    };
                    return Ok(());
                }
                if self.source_epoch==SourceEpoch::V25&&func=="조작단계"&&!signatures.contains_key(func) {
                    if args.len()!=1||args[0].resolved_pin.as_deref()!=Some("순서")||args[0].josa.is_some(){
                        return Err(ParseError{span:expr.span,message:"E_INPUT_PHASE_PIN: '(순서=원순번) 조작단계'의 필수 받는자리 하나를 명시하세요".into()});
                    }
                    self.manipulation_phase_calls.insert(expr.id,ManipulationPhaseCallBinding{
                        definition:"B1.DEF.INPUT_PHASE.R1",ordinal_pin:"B1.PIN.INPUT_PHASE.ORDINAL.R1"});
                    return Ok(());
                }
                if self.source_epoch==SourceEpoch::V25&&func=="폐기하기" {
                    if signatures.contains_key(func){return Err(ParseError{span:expr.span,message:"E_VC04_RETIRE_AMBIGUOUS: 폐기하기의 사용자 정의와 등록 정의가 경쟁합니다".into()});}
                    if args.len()!=1||args[0].resolved_pin.as_deref()!=Some("대상")||args[0].josa.is_some(){return Err(ParseError{span:expr.span,message:"E_VC04_RETIRE_PIN: '(대상=표적) 폐기하기'의 필수 받는자리 하나만 사용하세요".into()});}
                    self.retirement_commands.insert(expr.id,RetirementCommandBinding{definition:"VC04.DEF.PYEGIHAGI.R1",target_pin:"VC04.PIN.PYEGIHAGI.TARGET.R1"});
                    return Ok(());
                }
                if self.source_epoch==SourceEpoch::V25&&matches!(func.as_str(),"가리키기"|"읽기") {
                    if signatures.contains_key(func){return Err(ParseError{span:expr.span,message:format!("E_VC04_REFERENCE_AMBIGUOUS: 사용자 정의와 등록 `{func}`{particle} 경쟁합니다",
                        particle = crate::name_particle(&func, "가"))});}
                    if let Some(error)=self.whole_name_read_as_particle(args,func){return Err(error);}
                    if args.len()!=1||args[0].resolved_pin.is_some()||args[0].josa.is_some(){return Err(ParseError{span:expr.span,message:format!("E_VC04_REFERENCE_RECEIVER: '{} {func}'의 값 받는자리 하나만 사용하세요",if func=="읽기"{"가리킴값"}else{"임자값"})});}
                    let binding=if func=="가리키기" {SubjectReferenceCallBinding{definition:"VC04.DEF.GARIKIGI.R1",receiver_pin:"VC04.PIN.GARIKIGI.TARGET.R1"}}
                        else {SubjectReferenceCallBinding{definition:"VC04.DEF.ILGI.R1",receiver_pin:"VC04.PIN.ILGI.REFERENCE.R1"}};
                    self.subject_reference_calls.insert(expr.id,binding);
                    return Ok(());
                }
                if self.source_epoch == SourceEpoch::V25 {
                    use crate::stdlib::vc17;
                    if func == "바꾸기" && args.iter().any(|arg| arg.resolved_pin.as_deref() == Some("바꿀셈씨")) {
                        if signatures.contains_key(func) {
                            return Err(ParseError { span: expr.span, message: vc17::AdmissionError::Ambiguous.to_string() });
                        }
                        vc17::bind_source_pins(func, args).map_err(|error|
                            ParseError { span: expr.span, message: error.to_string() })?;
                        self.vc17_named_calls.insert(expr.id, vc17::Definition::CollectionTransform);
                        return Ok(());
                    }
                    if let Some(export) = vc17::course_export(func) {
                        if signatures.contains_key(export.surface) || signatures.contains_key(func.as_str()) {
                            return Err(ParseError { span: expr.span, message: vc17::AdmissionError::Ambiguous.to_string() });
                        }
                        if args.len() != export.pins.len()
                            || args.iter().any(|arg| arg.resolved_pin.is_none() || arg.josa.is_some()) {
                            return Err(ParseError { span: expr.span, message: vc17::AdmissionError::PinSet.to_string() });
                        }
                        for arg in args.iter() {
                            let pin = arg.resolved_pin.as_deref().expect("checked explicit pin");
                            if !export.pins.iter().any(|declared| declared.name == pin) {
                                let span = self.authored_pin_label_spans.get(&arg.id).copied().unwrap_or(arg.span);
                                return Err(ParseError {
                                    span,
                                    message: format!("핀 '{pin}'{particle} 찾을 수 없습니다",
                                        particle = crate::name_particle(&pin, "을")),
                                });
                            }
                        }
                        vc17::bind_source_pins(export.surface, args).map_err(|error|
                            ParseError { span: expr.span, message: error.to_string() })?;
                        self.vc17_named_calls.insert(expr.id, export.definition);
                        return Ok(());
                    }
                }
                let func_name = func.clone();
                self.record_registered_call(expr.id, expr.span, &func_name);
                let call_span = if crate::stdlib::is_retired_integer_spelling(&func_name) {
                    self.authored_call_name_spans.get(&expr.id).copied().unwrap_or(expr.span)
                } else { expr.span };
                let resolved = self.resolve_call_target(&func_name, known_seeds, call_span)?;
                self.record_authored_call(expr.id, &func_name, &resolved.0);
                if self.labelled_in_calls.contains(&expr.id) && self.acting_callables.contains(&resolved.0) {
                    return Err(ParseError { span: expr.span, message:
                        format!("E_CALL_IN_ACTION: `인`은 셈씨를 부를 때만 붙입니다. `{func_name}` 이름은 셈씨가 아니니 `인`을 빼고 `(받는자리=값) {func_name}` 꼴로 적으세요") });
                }
                self.resolve_attached_arguments(args, expr.id, expr.span, &resolved.0, signatures)?;
                // DDL projections supply their original definitions in the
                // same signature table. Legacy builtin signatures alone are
                // not particle authority for newly admitted J1 boundaries.
                if !signatures.contains_key(&resolved.0) {
                    if let Some(arg) = args.iter().find(|arg|
                        self.implicit_j1_numeric_particles.contains(&arg.id)) {
                        let span = self.authored_particle_spans.get(&arg.id).copied().unwrap_or(arg.span);
                        return Err(ParseError { span, message: "E_PARTICLE_NAME_UNRESOLVED: 해당 호출에 등록된 받는자리를 확인할 수 없습니다".into() });
                    }
                }
                // RD-684/685/688: resolve a named builtin through its sealed
                // definition/pins before projecting its existing WorkCost name.
                // Authored owners and legacy positional calls keep their paths.
                if self.source_epoch == SourceEpoch::V25
                    && !signatures.contains_key(&resolved.0) {
                    use crate::stdlib::vc17::{self, Definition};
                    let named = args.iter().any(|arg| arg.resolved_pin.is_some());
                    let definition = match resolved.0.as_str() {
                        "바꾸기" if args.len() == 3 => Some(Definition::TextReplace),
                        "자르기" if named => Some(Definition::Jareugi),
                        "찾아보기" => Some(Definition::Chajabogi),
                        "첫번째" => Some(Definition::Cheotbeonjje),
                        "마지막" => Some(Definition::Majimak),
                        "붙이기" if args.iter().any(|arg|
                            matches!(arg.resolved_pin.as_deref(), Some("글차림" | "사이글"))) =>
                            Some(Definition::TextJoin),
                        "붙이기" if args.iter().any(|arg|
                            matches!(arg.resolved_pin.as_deref(), Some("앞차림" | "뒤차림"))) =>
                            Some(Definition::SequenceConcat),
                        // Exact existing RD-675 owner. Other proposed length
                        // labels remain rejected by the common named-pin gate.
                        "길이" if args.len() == 1
                            && args[0].resolved_pin.as_deref() == Some("대상")
                            && args[0].josa.is_none() => Some(Definition::Giri),
                        "포함하나" if named => Some(Definition::Pohamhana),
                        "들어있나" if named => Some(Definition::Deureoitna),
                        "글로" if named => Some(Definition::Geulro),
                        "다듬기" if named => Some(Definition::Dadumgi),
                        "숫자로" if named => Some(Definition::Sujaro),
                        "제거" if named => Some(Definition::Jego),
                        "추가" if named => Some(Definition::Chuga),
                        _ => None,
                    };
                    // Existing direct legacy collection signatures remain valid.
                    // They do not acquire the new registered pin identity: select
                    // them only by their existing complete canonical pin set.
                    let legacy_direct=func_name==resolved.0
                        && matches!(resolved.0.as_str(),"제거"|"추가")
                        && crate::stdlib::minimal_stdlib_sigs().iter().any(|signature|
                            signature.name==resolved.0 && signature.params.len()==args.len()
                            && signature.params.iter().all(|pin|args.iter().filter(|arg|
                                arg.josa.is_none() && arg.resolved_pin.as_deref()==Some(*pin)).count()==1));
                    if let Some(definition) = definition.filter(|_|!legacy_direct) {
                        // `(값들의 첫번째)` is the advised spelling of `((값들) 첫번째)`.
                        if let [ArgBinding { resolved_pin: None, josa, .. }] = args.as_mut_slice() {
                            if josa.as_deref() == Some("의") { *josa = None; }
                        }
                        vc17::bind_source_pins(&resolved.0, args).map_err(|error|
                            ParseError { span: expr.span, message: error.to_string() })?;
                        self.vc17_named_calls.insert(expr.id, definition);
                        *func = resolved.0;
                        return Ok(());
                    }
                    // 원문에 이 이름을 적은 부름만 본다. 일본어 셈씨는 등록된 이름표를 이은 뒤
                    // 한국어 이름으로 오고, `1..=3`은 파서가 이름표를 붙여 만든다.
                    let written = self.authored_call_name_spans.get(&expr.id)
                        .and_then(|span| self.source.get(span.start..span.end))
                        .filter(|written| crate::stdlib::canonicalize_stdlib_alias(written)
                            == crate::stdlib::canonicalize_stdlib_alias(&resolved.0));
                    if let Some((index, message)) = written.and_then(|written|
                        crate::stdlib::unregistered_pin(&resolved.0, written, args)) {
                        let arg = &args[index];
                        let span = self.authored_pin_label_spans.get(&arg.id).copied().unwrap_or(arg.span);
                        return Err(ParseError { span, message });
                    }
                }
                if *func != resolved.1 {
                    *func = resolved.1;
                }
                if self.is_transform_call(&resolved.0) {
                    refuse_hidden_definition(&resolved.0, expr.span, signatures)?;
                    self.normalize_transform_call(args, &resolved.0, expr.span)?;
                } else {
                    self.apply_defaults_to_call(args, &resolved.0, expr.span, signatures)?;
                    self.record_attached_call_return(expr.id, args);
                }
            }
            ExprKind::FieldAccess { target, .. } => {
                self.apply_defaults_in_expr(target, signatures, known_seeds)?;
            }
            ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => {
                for element in elements {
                    self.apply_defaults_in_expr(element, signatures, known_seeds)?;
                }
            }
            ExprKind::SelectionPlace { target, index } => {
                self.apply_defaults_in_expr(target, signatures, known_seeds)?;
                self.apply_defaults_in_expr(index, signatures, known_seeds)?;
            }
            ExprKind::MultiAxisSelection(selection) => {
                for child in selection.children_mut() {
                    self.apply_defaults_in_expr(child, signatures, known_seeds)?;
                }
            }
            ExprKind::Choice { condition, then_value, else_value } => { self.apply_defaults_in_expr(condition, signatures, known_seeds)?; self.apply_defaults_in_expr(then_value, signatures, known_seeds)?; self.apply_defaults_in_expr(else_value, signatures, known_seeds)?; }
            ExprKind::Infix { left, right, .. } => {
                self.apply_defaults_in_expr(left, signatures, known_seeds)?;
                self.apply_defaults_in_expr(right, signatures, known_seeds)?;
            }
            ExprKind::Suffix { value, .. } => {
                self.apply_defaults_in_expr(value, signatures, known_seeds)?;
            }
            ExprKind::SeedLiteral{body,..}=>self.apply_defaults_in_expr(body,signatures,known_seeds)?,
            ExprKind::FunctionBlock{statements,result}=>{self.apply_defaults_in_body(statements,signatures,known_seeds)?;self.apply_defaults_in_expr(result,signatures,known_seeds)?;},
            ExprKind::Thunk(body) => {
                self.apply_defaults_in_body(body, signatures, known_seeds)?;
            }
            ExprKind::Eval { thunk, .. } => {
                self.apply_defaults_in_expr(thunk, signatures, known_seeds)?;
            }
            ExprKind::Pipe { stages } => {
                self.apply_defaults_in_pipe(stages, signatures, known_seeds)?;
            }
            ExprKind::Pack { fields } => {
                for (_, value) in fields.iter_mut() {
                    self.apply_defaults_in_expr(value, signatures, known_seeds)?;
                }
            }
            ExprKind::ProductConstruction { fields, .. } => {
                for field in fields {
                    self.apply_defaults_in_expr(&mut field.expr, signatures, known_seeds)?;
                }
            }
            ExprKind::TemplateRender { inject, .. } => {
                for (_, value) in inject.iter_mut() {
                    self.apply_defaults_in_expr(value, signatures, known_seeds)?;
                }
            }
            ExprKind::FormulaEval { inject, .. } => {
                for (_, value) in inject.iter_mut() {
                    self.apply_defaults_in_expr(value, signatures, known_seeds)?;
                }
            }
            ExprKind::Nuance { expr, .. } => {
                self.apply_defaults_in_expr(expr, signatures, known_seeds)?;
            }
            _ => {}
        }
        self.bind_bytes_call(expr)?;
        Ok(())
    }

    pub(super) fn bind_bytes_call(&mut self, expr: &Expr) -> Result<(), ParseError> {
        if let ExprKind::Call { func, args } = &expr.kind {
            if let Some(operation) = crate::bytes::BytesConversion::from_registered_surface(func) {
                operation.validate(args, expr.span)?;
                self.bytes_calls.insert(expr.id, operation);
            }
        }
        Ok(())
    }

    pub(super) fn apply_defaults_in_pipe(
        &mut self,
        stages: &mut Vec<Expr>,
        signatures: &HashMap<String, Vec<ParamPin>>,
        known_seeds: &HashSet<String>,
    ) -> Result<(), ParseError> {
        for index in 0..stages.len() {
            let prev_is_template = if index > 0 {
                matches!(stages[index - 1].kind, ExprKind::Template(_))
            } else {
                false
            };
            let stage = &mut stages[index];
            if matches!(&stage.kind, ExprKind::Call { func, .. } if self.product_definitions.contains_key(func)) {
                // Explicit Product fields have no implicit flow/current-item pin.
                self.apply_defaults_in_expr(stage, signatures, known_seeds)?;
                continue;
            }
            match &mut stage.kind {
                ExprKind::Call { args, func } => {
                    for arg in args.iter_mut() {
                        self.apply_defaults_in_expr(&mut arg.expr, signatures, known_seeds)?;
                    }
                    let func_name = func.clone();
                    self.record_registered_call(stage.id, stage.span, &func_name);
                    let call_span = if crate::stdlib::is_retired_integer_spelling(&func_name) {
                        self.authored_call_name_spans.get(&stage.id).copied().unwrap_or(stage.span)
                    } else { stage.span };
                    let resolved = self.resolve_call_target(&func_name, known_seeds, call_span)?;
                    self.record_authored_call(stage.id, &func_name, &resolved.0);
                    if *func != resolved.1 {
                        *func = resolved.1;
                    }
                    refuse_hidden_definition(&resolved.0, stage.span, signatures)?;
                    if index > 0 && resolved.0 == "채우기" && prev_is_template {
                        return Err(ParseError {
                            span: stage.span,
                            message: "Gate0: 글무늬{...} 해서 (키=값, ...) 채우기는 금지입니다. (<키=값, ...>) 글무늬{...}를 사용하세요".to_string(),
                        });
                    }
                    if index > 0 {
                        if let Some(params) = signatures.get(&resolved.0) {
                            self.inject_flow_into_call(args, params, stage.span)?;
                        } else if self.is_transform_call(&resolved.0) {
                            self.inject_flow_into_transform(args, &resolved.0, stage.span)?;
                        }
                    }
                    if self.is_transform_call(&resolved.0) {
                        self.normalize_transform_call(args, &resolved.0, stage.span)?;
                    } else {
                        self.apply_defaults_to_call(args, &resolved.0, stage.span, signatures)?;
                    }
                }
                _ => {
                    self.apply_defaults_in_expr(stage, signatures, known_seeds)?;
                }
            }
            self.bind_bytes_call(stage)?;
        }
        Ok(())
    }

    pub(super) fn inject_flow_into_call(
        &mut self,
        args: &mut Vec<ArgBinding>,
        params: &[ParamPin],
        span: Span,
    ) -> Result<(), ParseError> {
        if args
            .iter()
            .any(|arg| matches!(arg.binding_reason, BindingReason::FlowInjected))
        {
            return Ok(());
        }
        let used = self.collect_used_pins_for_flow(args, params, span)?;
        let mut object_candidates = Vec::new();
        for (idx, param) in params.iter().enumerate() {
            if used[idx] {
                continue;
            }
            if param.josa_list.iter().any(|j| j == "을" || j == "를") {
                object_candidates.push(idx);
            }
        }
        let target = if object_candidates.len() == 1 {
            Some(object_candidates[0])
        } else if object_candidates.len() > 1 {
            return Err(ParseError {
                span,
                message: "PIPE-FLOW-INJECT-AMBIGUOUS: 흐름값 주입 대상이 모호합니다".to_string(),
            });
        } else {
            let mut missing_required = Vec::new();
            for (idx, param) in params.iter().enumerate() {
                if used[idx] {
                    continue;
                }
                if !param.optional && param.default_value.is_none() {
                    missing_required.push(idx);
                }
            }
            if missing_required.len() == 1 {
                Some(missing_required[0])
            } else if missing_required.len() > 1 {
                return Err(ParseError {
                    span,
                    message: "PIPE-FLOW-INJECT-AMBIGUOUS: 흐름값 주입 대상이 모호합니다"
                        .to_string(),
                });
            } else {
                None
            }
        };

        if let Some(idx) = target {
            let expr = Expr::new(self.next_id(), span, ExprKind::FlowValue);
            args.push(ArgBinding {
                id: self.next_id(),
                span,
                expr,
                josa: None,
                resolved_pin: Some(params[idx].pin_name.clone()),
                binding_reason: BindingReason::FlowInjected,
            });
        }
        Ok(())
    }

    pub(super) fn is_transform_call(&self, func: &str) -> bool {
        matches!(func, "채우기" | "풀기")
    }

    pub(super) fn inject_flow_into_transform(
        &mut self,
        args: &mut Vec<ArgBinding>,
        func: &str,
        span: Span,
    ) -> Result<(), ParseError> {
        if args
            .iter()
            .any(|arg| matches!(arg.binding_reason, BindingReason::FlowInjected))
        {
            return Ok(());
        }
        let expr = Expr::new(self.next_id(), span, ExprKind::FlowValue);
        args.insert(
            0,
            ArgBinding {
                id: self.next_id(),
                span,
                expr,
                josa: None,
                resolved_pin: if func == "채우기" {
                    Some("무늬".to_string())
                } else {
                    Some("식".to_string())
                },
                binding_reason: BindingReason::FlowInjected,
            },
        );
        Ok(())
    }

    pub(super) fn normalize_transform_call(
        &mut self,
        args: &mut Vec<ArgBinding>,
        func: &str,
        span: Span,
    ) -> Result<(), ParseError> {
        let mut value_expr: Option<Expr> = None;
        let mut pack_expr: Option<Expr> = None;
        let mut pack_fields: Vec<(String, Expr)> = Vec::new();
        let mut seen_keys = HashSet::new();
        // `(x=3)인 식 풀기` already names both arguments. They keep their ids so
        // the authored evaluation order still finds them.
        let mut value_id = None;
        let mut pack_id = None;

        for arg in args.drain(..) {
            if matches!(arg.binding_reason, BindingReason::FlowInjected) {
                if value_expr.is_some() {
                    return Err(ParseError {
                        span,
                        message: format!("{}: 흐름값이 중복되었습니다", func),
                    });
                }
                value_expr = Some(arg.expr);
                continue;
            }
            if let Some(pin) = &arg.resolved_pin {
                if pin == "무늬" || pin == "식" {
                    if value_expr.is_some() {
                        return Err(ParseError {
                            span,
                            message: format!("{}: 값 인자가 중복되었습니다", func),
                        });
                    }
                    value_id = Some(arg.id);
                    value_expr = Some(arg.expr);
                    continue;
                }
                if pin == "주입" {
                    if pack_expr.is_some() || !pack_fields.is_empty() {
                        return Err(ParseError {
                            span,
                            message: format!("{}: 주입은 하나만 허용됩니다", func),
                        });
                    }
                    pack_id = Some(arg.id);
                    pack_expr = Some(arg.expr);
                    continue;
                }
                if pack_expr.is_some() {
                    return Err(ParseError {
                        span,
                        message: format!("{}: 주입은 하나만 허용됩니다", func),
                    });
                }
                if seen_keys.contains(pin) {
                    return Err(ParseError {
                        span,
                        message: format!("{}: 키 '{}'{particle} 중복되었습니다", func, pin, particle = crate::name_particle(&pin, "가")),
                    });
                }
                seen_keys.insert(pin.clone());
                pack_fields.push((pin.clone(), arg.expr));
                continue;
            }
            if value_expr.is_none() {
                value_expr = Some(arg.expr);
                continue;
            }
            return Err(ParseError {
                span,
                message: format!("{}: 인자는 값:핀 또는 파이프 값만 허용됩니다", func),
            });
        }

        let Some(value_expr) = value_expr else {
            return Err(ParseError {
                span,
                message: format!("{}: 값 인자가 필요합니다", func),
            });
        };
        if func == "채우기" && matches!(value_expr.kind, ExprKind::Template(_)) {
            return Err(ParseError {
                span: value_expr.span,
                message: "Gate0: 글무늬{...} 채우기는 금지입니다. (<키=값, ...>) 글무늬{...}를 사용하세요".to_string(),
            });
        }
        let pack_expr = if let Some(pack_expr) = pack_expr {
            pack_expr
        } else {
            Expr::new(
                self.next_id(),
                span,
                ExprKind::Pack {
                    fields: pack_fields,
                },
            )
        };

        let mut value_arg = self.new_arg_binding(value_expr);
        value_arg.resolved_pin = Some(if func == "채우기" { "무늬" } else { "식" }.to_string());
        let mut pack_arg = self.new_arg_binding(pack_expr);
        pack_arg.resolved_pin = Some("주입".to_string());
        if let (Some(value_id), Some(pack_id)) = (value_id, pack_id) {
            value_arg.id = value_id;
            pack_arg.id = pack_id;
        }
        args.push(value_arg);
        args.push(pack_arg);
        Ok(())
    }

    pub(super) fn collect_used_pins_for_flow(
        &self,
        args: &[ArgBinding],
        params: &[ParamPin],
        span: Span,
    ) -> Result<Vec<bool>, ParseError> {
        let mut used = vec![false; params.len()];
        let mut positional = Vec::new();

        for arg in args {
            if let Some(fixed_pin) = &arg.resolved_pin {
                let idx = params
                    .iter()
                    .position(|p| p.pin_name == *fixed_pin)
                    .ok_or_else(|| ParseError {
                        span,
                        message: format!("핀 '{}'을(를) 찾을 수 없습니다", fixed_pin),
                    })?;
                if used[idx] {
                    return Err(ParseError {
                        span: self.authored_pin_label_spans.get(&arg.id).copied().unwrap_or(span),
                        message: format!("핀 '{}' 인자가 중복되었습니다", params[idx].pin_name),
                    });
                }
                if let Some(josa) = &arg.josa {
                    if !params[idx].josa_list.iter().any(|j| j == josa) {
                        return Err(ParseError {
                            span,
                            message: format!(
                                "핀 '{}'에 조사 '{}'를 사용할 수 없습니다",
                                params[idx].pin_name, josa
                            ),
                        });
                    }
                }
                used[idx] = true;
                continue;
            }
            if let Some(josa) = &arg.josa {
                let candidates: Vec<usize> = params
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.josa_list.iter().any(|j| j == josa))
                    .map(|(i, _)| i)
                    .collect();
                if candidates.is_empty() {
                    return Err(ParseError {
                        span,
                        message: format!("조사 '{}'에 해당하는 핀이 없습니다", josa),
                    });
                }
                if candidates.len() > 1 {
                    return Err(ParseError {
                        span,
                        message: format!("조사 '{}'가 모호합니다: 값:핀으로 고정하세요", josa),
                    });
                }
                let idx = candidates[0];
                if used[idx] {
                    return Err(ParseError {
                        span,
                        message: format!("핀 '{}' 인자가 중복되었습니다", params[idx].pin_name),
                    });
                }
                used[idx] = true;
                continue;
            }
            positional.push(arg);
        }

        let mut pos_iter = positional.into_iter();
        for used_slot in used.iter_mut() {
            if *used_slot {
                continue;
            }
            if pos_iter.next().is_some() {
                *used_slot = true;
            } else {
                break;
            }
        }
        Ok(used)
    }

    pub(super) fn resolve_call_target(
        &self,
        func: &str,
        known_seeds: &HashSet<String>,
        span: Span,
    ) -> Result<(String, String), ParseError> {
        if let Some(owner) = self.registered_forms.get(func) {
            // The old normalizer keeps the authored short tail on names such as 더하.
            if self.source_epoch != SourceEpoch::V25 && func == format!("{owner}기") {
                return Ok((owner.clone(), func.to_owned()));
            }
            return Ok((owner.clone(), owner.clone()));
        }
        if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence
            && crate::stdlib::is_retired_integer_spelling(func) && !known_seeds.contains(func) {
            return Err(ParseError { span, message: crate::stdlib::integer_migration_message(func) });
        }
        if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence
            && !known_seeds.contains(func) {
            if let Some(message) = crate::type_names::absent_number_message(func) {
                return Err(ParseError { span, message });
            }
        }
        if self.source_epoch == SourceEpoch::V25 && !known_seeds.contains(func) {
            if let Some(base) = func.strip_suffix('기') {
                let preferred = format!("{base}하기");
                if self.registered_forms.get(&preferred).is_some_and(|owner| owner == base) {
                    return Err(ParseError { span, message: format!(
                        "E_REGISTERED_FORM_REQUIRED: '{func}' 대신 '{preferred}'{particle} 쓰세요. 조사가 맞지 않으면 값을 괄호로 묶어 이름 뒤에 붙이지 않고 앞에 놓으세요. 예: `(7) {preferred}`",
                        particle = crate::name_particle(&preferred, "를")) });
                }
            }
        }
        let resolved = resolve_known_call_target(func, known_seeds, span)?;
        if self.source_epoch == SourceEpoch::V25 && !known_seeds.contains(func) {
            if let Some(seed) = self.registered_definitions.values().find(|seed| {
                seed.canonical_name == resolved.0 && !seed.callable_surface_names().iter().any(|form| form == func)
            }) {
                // 연구82 §3-1: `두배고`, `돕다고` put the ending on the name itself.
                let offer = seed.registered_form_for(func).map(|form| {
                    // `…면` ends in a final consonant, the other endings do not.
                    let particle = crate::name_particle(&form, "를");
                    format!(". '{form}'{particle} 쓰세요")
                }).unwrap_or_default();
                return Err(ParseError { span, message: format!(
                    "E_REGISTERED_FORM_REQUIRED: '{func}'{particle} 등록된 호출 꼴이 아닙니다{offer}",
                    particle = crate::name_particle(&func, "은")) });
            }
        }
        if crate::bytes::BytesConversion::from_registered_surface(&resolved.0).is_some()
            && func != resolved.0 {
            return Err(ParseError {
                span,
                message: format!("E_REGISTERED_FORM_REQUIRED: '{}'{particle} 등록된 UTF-8 변환 표면이 아닙니다", func,
                    particle = crate::name_particle(&func, "은")),
            });
        }
        if self.source_epoch == SourceEpoch::V25 && !known_seeds.contains(func)
            && self.registered_definitions.values().any(|seed| {
                seed.alternate_forms.iter().any(|stem| {
                    func == stem || (resolved.0 == *stem && func != seed.canonical_name)
                })
            }) {
            return Err(ParseError {
                span,
                message: format!("E_REGISTERED_FORM_REQUIRED: '{func}'{particle} 등록된 호출 꼴이 아닙니다. 줄기에 등록 어미를 붙여 쓰세요",
                    particle = crate::name_particle(&func, "은")),
            });
        }
        if self.explicitly_registered_owners.contains(&resolved.0) {
            return Err(ParseError {
                span,
                message: format!(
                    "E_REGISTERED_FORM_REQUIRED: '{}'{particle} 명시적으로 등록된 호출 표면이 아닙니다",
                    func,
                    particle = crate::name_particle(&func, "은")
                ),
            });
        }
        Ok(resolved)
    }

    pub(super) fn record_registered_call(&mut self, id: NodeId, span: Span, form: &str) {
        if let Some(candidates) = self.registered_form_candidates.get(form) {
            self.registered_call_candidates
                .insert(id, candidates.clone());
            self.registered_call_spans.insert(id, span);
        }
    }

    fn record_authored_call(&mut self, id: NodeId, form: &str, resolved: &str) {
        let candidates = self.authored_owner_candidates(form, resolved);
        if !candidates.is_empty() {
            self.authored_call_candidates.insert(id, candidates);
        }
    }

    pub(super) fn authored_owner_candidates(&self, form: &str, resolved: &str) -> Vec<NodeId> {
        // Preserve an explicitly registered alternate's exact overload subset.
        // The shared resolver may retain an admitted legacy call tail. Reuse
        // the declaration's existing surface set, never guess suffixes here.
        let mut candidates = self.registered_form_candidates.get(form).cloned()
            .unwrap_or_else(|| self.registered_definitions.values()
                .filter(|seed| seed.callable_surface_names().iter().any(|name| name == resolved))
                .map(|seed| seed.id).collect());
        candidates.sort_unstable();
        candidates.dedup();
        candidates
    }

    pub(super) fn apply_defaults_to_call(
        &mut self,
        args: &mut Vec<ArgBinding>,
        func: &str,
        span: Span,
        signatures: &HashMap<String, Vec<ParamPin>>,
    ) -> Result<(), ParseError> {
        let Some(params) = signatures.get(func) else {
            if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence {
                let written = self.source.get(span.start..span.end)
                    .and_then(|text| text.trim_end().rsplit(|ch: char| ch.is_whitespace() || ch == ')').next())
                    .filter(|word| crate::stdlib::canonicalize_stdlib_alias(word)
                        == crate::stdlib::canonicalize_stdlib_alias(func))
                    .unwrap_or(func);
                if let [arg] = args.as_slice() {
                    let value = self.source.get(arg.expr.span.start..arg.expr.span.end).unwrap_or("");
                    if let Some(message) = crate::stdlib::degree_argument(func, written, value, arg.josa.as_deref()) {
                        let span = self.authored_particle_spans.get(&arg.id).copied().unwrap_or(arg.span);
                        return Err(ParseError { span, message });
                    }
                }
                if !self.j1_executable_type_roles
                    && crate::stdlib::bind_builtin_particles(func, written, args)
                {
                    return Ok(());
                }
                if let Some((index, message)) = crate::stdlib::unregistered_particle(func, written, args) {
                    let arg = &args[index];
                    let span = self.authored_particle_spans.get(&arg.id).copied().unwrap_or(arg.span);
                    return Err(ParseError { span, message });
                }
            }
            return Ok(());
        };
        let authored_arg_count = args.len();
        let written = self.written_args(args);
        let mut bound = vec![None; params.len()];
        let mut used = vec![false; params.len()];
        let mut positional = Vec::new();

        for mut arg in args.drain(..) {
            if let Some(fixed_pin) = &arg.resolved_pin {
                let idx = params
                    .iter()
                    .position(|p| p.pin_name == *fixed_pin)
                    .ok_or_else(|| ParseError {
                        span,
                        message: format!("핀 '{}'{particle} 찾을 수 없습니다", fixed_pin,
                            particle = crate::name_particle(&fixed_pin, "을")),
                    })?;
                if used[idx] {
                    return Err(ParseError {
                        span: self.authored_pin_label_spans.get(&arg.id).copied().unwrap_or(span),
                        message: format!("핀 '{}'에 인자가 중복되었습니다", params[idx].pin_name),
                    });
                }
                if let Some(josa) = &arg.josa {
                    if !params[idx].josa_list.iter().any(|j| j == josa) {
                        return Err(ParseError {
                            span,
                            message: format!(
                                "핀 '{}'에 조사 '{}'는 허용되지 않습니다",
                                params[idx].pin_name, josa
                            ),
                        });
                    }
                }
                if !matches!(arg.binding_reason, BindingReason::FlowInjected) {
                    arg.binding_reason = BindingReason::UserFixed;
                }
                bound[idx] = Some(arg);
                used[idx] = true;
                continue;
            }
            if let Some(josa) = arg.josa.clone() {
                let candidates: Vec<usize> = params
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.josa_list.iter().any(|j| j == &josa))
                    .map(|(i, _)| i)
                    .collect();
                if candidates.is_empty() {
                    let mut arg = arg;
                    let particle = self.tokens.iter().find(|token|
                        token.span.start >= arg.expr.span.end && token.span.end <= span.end
                        && matches!(&token.kind, TokenKind::Josa(value) if value == &josa));
                    // Only a contiguous name can be recovered. Explicit `~` or
                    // whitespace must not silently become part of another name.
                    let contiguous = particle.is_some_and(|token| token.span.start == arg.expr.span.end);
                    // Once v25 has resolved an existing value boundary, an
                    // unregistered particle cannot turn it into a new name.
                    let bound_value = self.source_epoch == SourceEpoch::V25
                        && matches!(&arg.expr.kind, ExprKind::Var(name) if self.pattern_name_is_bound(name));
                    if bound_value || !contiguous || !self.merge_josa_into_expr(&mut arg.expr, &josa) {
                        let particle_span = self.authored_particle_spans.get(&arg.id).copied()
                            .filter(|_| self.implicit_j1_numeric_particles.contains(&arg.id))
                            .or_else(|| particle.map(|token| self.to_ast_span(token.span))).unwrap_or(arg.span);
                        return Err(ParseError {
                            span: particle_span,
                            message: self.particle_unknown(func, span, &josa, params),
                        });
                    }
                    arg.josa = None;
                    if !matches!(arg.binding_reason, BindingReason::FlowInjected) {
                        arg.binding_reason = BindingReason::Positional;
                    }
                    positional.push(arg);
                    continue;
                }
                if candidates.len() > 1 {
                    return Err(ParseError {
                        span,
                        message: self.particle_ambiguous(func, span, &josa, params, &written,
                            &format!("조사 '{}'가 모호합니다. 값:핀 또는 ~조사로 고정하세요", josa)),
                    });
                }
                let idx = candidates[0];
                if used[idx] {
                    return Err(ParseError {
                        span,
                        message: self.particle_repeated(func, span, &params[idx].pin_name, params,
                            &format!("핀 '{}'에 인자가 중복되었습니다", params[idx].pin_name)),
                    });
                }
                let mut arg = arg;
                arg.resolved_pin = Some(params[idx].pin_name.clone());
                arg.binding_reason = if matches!(arg.binding_reason, BindingReason::UserFixed) {
                    BindingReason::UserFixed
                } else {
                    BindingReason::Dictionary
                };
                bound[idx] = Some(arg);
                used[idx] = true;
            } else {
                positional.push(arg);
            }
        }

        let mut pos_iter = positional.into_iter();
        let mut missing_required = Vec::new();
        for (idx, slot) in bound.iter_mut().enumerate() {
            if slot.is_some() {
                continue;
            }
            if let Some(mut arg) = pos_iter.next() {
                arg.resolved_pin = Some(params[idx].pin_name.clone());
                arg.binding_reason = BindingReason::Positional;
                *slot = Some(arg);
                continue;
            }
            if let Some(default_value) = &params[idx].default_value {
                let mut arg = self.new_arg_binding(default_value.clone());
                arg.resolved_pin = Some(params[idx].pin_name.clone());
                *slot = Some(arg);
                continue;
            }
            if params[idx].optional {
                let expr = Expr::new(self.next_id(), span, ExprKind::Literal(Literal::None));
                let mut arg = self.new_arg_binding(expr);
                arg.resolved_pin = Some(params[idx].pin_name.clone());
                *slot = Some(arg);
                continue;
            }
            missing_required.push(idx);
        }

        if pos_iter.next().is_some() {
            return Err(ParseError {
                span,
                message: if self.public_callable_context.is_some() {
                    "E_CALL_POSITIONAL_ARGUMENT_EXCESS: 인자 수가 너무 많습니다".to_string()
                } else {
                    "인자 수가 너무 많습니다".to_string()
                },
            });
        }

        if let Some((item_name, item_type, item_span)) = self.current_item_stack.last().cloned() {
            if missing_required.is_empty() && authored_arg_count == 0 {
                return Err(ParseError {
                    span,
                    message: "E_CURRENT_ITEM_NO_REQUIRED_PIN: current item을 받을 미충족 필수 pin이 없습니다".to_string(),
                });
            }
            if !missing_required.is_empty() {
                if missing_required.len() != 1 {
                    let pins = missing_required
                        .iter()
                        .map(|idx| params[*idx].pin_name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(ParseError {
                        span,
                        message: format!(
                            "E_CURRENT_ITEM_AMBIGUOUS: 현재 항목 결속 후보가 하나가 아닙니다: {pins}"
                        ),
                    });
                }
                let idx = missing_required[0];
                let expected = &params[idx].type_ref;
                if matches!(expected, TypeRef::Function { .. }) {
                    return Err(ParseError {
                        span,
                        message: format!(
                            "E_CURRENT_ITEM_OWNERSHIP_UNSAFE: 함수형 핀 '{}'에는 current item을 자동 결속하지 않습니다",
                            params[idx].pin_name
                        ),
                    });
                }
                if !Self::current_item_type_compatible(&item_type, expected) {
                    return Err(ParseError {
                        span,
                        message: format!(
                            "E_CURRENT_ITEM_TYPE_MISMATCH: current item은 핀 '{}' 타입과 안전하게 맞지 않습니다",
                            params[idx].pin_name
                        ),
                    });
                }
                let expr = Expr::new(self.next_id(), item_span, ExprKind::Var(item_name));
                bound[idx] = Some(ArgBinding {
                    id: self.next_id(),
                    span,
                    expr,
                    josa: None,
                    resolved_pin: Some(params[idx].pin_name.clone()),
                    binding_reason: BindingReason::ContextItemInjected,
                });
            }
        } else if !missing_required.is_empty() {
            let pin = &params[missing_required[0]].pin_name;
            return Err(ParseError {
                span,
                message: format!("E_CALL_REQUIRED_PIN_MISSING: 필수 인자 '{pin}' 누락"),
            });
        }

        *args = bound.into_iter().flatten().collect();
        Ok(())
    }

    pub(super) fn current_item_type_compatible(actual: &TypeRef, expected: &TypeRef) -> bool {
        match (actual, expected) {
            (_, TypeRef::Infer) => true,
            (TypeRef::Infer, _) => false,
            _ => actual == expected,
        }
    }

    pub(super) fn merge_josa_into_expr(&self, expr: &mut Expr, josa: &str) -> bool {
        match &mut expr.kind {
            ExprKind::Var(name) => {
                name.push_str(josa);
                true
            }
            ExprKind::FieldAccess { field, .. } => {
                field.push_str(josa);
                true
            }
            _ => false,
        }
    }

}

impl Parser {
    fn bind_static_algebra_calls(&mut self,program:&CanonProgram)->Result<(),ParseError> {
        if self.source_epoch!=SourceEpoch::V25 {return Ok(());}
        fn equality(t:&TypeRef)->bool {matches!(t,TypeRef::Applied{name,args} if name=="보임" && matches!(args.as_slice(),[TypeRef::AlgebraEquality{..}]))}
        let mut global=HashSet::new();
        for TopLevelItem::SeedDef(seed) in &program.items {
            global.insert(seed.canonical_name.clone());
            global.extend(seed.callable_surface_names());
        }
        for stmt in &program.root_stmts {
            match stmt {
                Stmt::Definition{name,..}|Stmt::DerivedBinding{name,..}=>{global.insert(name.clone());},
                Stmt::Mutate{target,..}=>{if let ExprKind::Var(name)=&target.kind {global.insert(name.clone());}},
                _=>{},
            }
        }
        for TopLevelItem::SeedDef(seed) in &program.items {
            if !seed.result_type.as_ref().is_some_and(equality) {continue;}
            let Some(body)=&seed.body else {continue;};
            let mut local:HashSet<String>=seed.params.iter().map(|p|p.pin_name.clone()).collect();
            if let Some(header)=&seed.proof_header {local.extend(header.evidence_bindings.iter().map(|b|b.local_name.clone()));}
            local.insert(seed.canonical_name.clone());
            for stmt in &body.stmts {
                let value=match stmt {Stmt::Definition{value,reaction:None,..}|Stmt::Mutate{value,deferred:false,..}=>Some(value),_=>None};
                if let Some(value)=value {
                    if let ExprKind::Call{func,args}=&value.kind {
                        let operation=StaticAlgebraOperation::from_surface(func);
                        if let Some(operation)=operation {
                            let fail=|span,message:&str|ParseError{span,message:message.into()};
                            if global.contains(func)||local.contains(func) {return Err(fail(value.span,"E_PROOF_CALL_SHADOWED: 정적 증명 조작이 동명 선언에 가려졌습니다"));}
                            let required:&[&str]=match operation{StaticAlgebraOperation::SubtractSame=>&["근거","항"],StaticAlgebraOperation::RewriteSides=>&["근거","왼","오른"],StaticAlgebraOperation::DivideSameNonzero=>&["근거","계수"]};
                            let mut pins=HashSet::new();
                            for arg in args {
                                let pin=arg.resolved_pin.as_deref().ok_or_else(||fail(arg.span,"E_PROOF_ALGEBRA_PIN: 정적 조작의 받는자리 이름을 명시하세요"))?;
                                if arg.josa.is_some()||!required.contains(&pin)||!pins.insert(pin) {return Err(fail(arg.span,"E_PROOF_ALGEBRA_PIN: 중복되거나 지원하지 않는 받는자리입니다"));}
                            }
                            if pins.len()!=required.len(){return Err(fail(value.span,"E_PROOF_ALGEBRA_PIN: 필수 받는자리가 누락되었습니다"));}
                            self.static_algebra_calls.insert(value.id,StaticAlgebraBinding{definition:seed.id,operation});
                        }
                    }
                }
                match stmt {
                    Stmt::Definition{name,..}|Stmt::DerivedBinding{name,..}=>{local.insert(name.clone());},
                    Stmt::DeclBlock{items,..}=>{for item in items {local.insert(item.name.clone());}},
                    _=>{},
                }
            }
        }
        Ok(())
    }
}

/// Calls of `채우기` and `풀기` are always read as the standard ones, so a source
/// that defines the same name can reach neither. Say that, not what is missing.
fn refuse_hidden_definition(
    func: &str, span: Span, signatures: &HashMap<String, Vec<ParamPin>>,
) -> Result<(), ParseError> {
    if !matches!(func, "채우기" | "풀기") || !signatures.contains_key(func) { return Ok(()); }
    let work = if func == "채우기" { "글무늬를 채우는" } else { "수식을 셈하는" };
    Err(ParseError { span, message: format!(
        "E_CALL_STANDARD_NAME: `{func}`{particle_2} {work} 표준 이름이라, 이 원문에서 만든 `{func}`{particle} 부를 수 없습니다. 만든 곳과 부르는 곳의 이름을 `내{func}`처럼 함께 바꾸세요",
        particle_2 = crate::name_particle(&func, "는"),
        particle = crate::name_particle(&func, "를")) })
}

#[cfg(test)]
mod hidden_definition_tests {
    fn refusal(source: &str) -> Option<String> {
        crate::parse_v25(source, "name.ddn").err().map(|error| error.message)
    }

    #[test]
    fn a_call_meant_for_the_definition_names_the_clash() {
        for name in ["채우기", "풀기"] {
            for (params, call) in [("()", "()"), ("(양:바른수)", "(3)"), ("(양:바른수)", "(양=3)"), ("()", "\"가\" 해서 ()")] {
                let source = format!("{params} {name}:움직씨 := {{ 1 보여주기. }}.\n{call} {name}.");
                assert!(refusal(&source).unwrap().contains("E_CALL_STANDARD_NAME"), "{source}");
            }
            let other = refusal(&format!("() {name}.")).unwrap();
            assert!(!other.contains("E_CALL_STANDARD_NAME"), "{other}");
            assert_eq!(refusal(&format!("() 내{name}:움직씨 := {{ 1 보여주기. }}.\n() 내{name}.")), None);
        }
    }
}
