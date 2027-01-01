use crate::ast::*;
use crate::lexer::{Lexer, TokenKind};
use crate::parser::ParseError;
use crate::stdlib::minimal_stdlib_sigs;
use crate::term_map;
use std::collections::{HashMap, HashSet};

/// Bind AST occurrences by their role and the selected public declaration.
/// Raw source/token bytes and local binder spelling remain untouched. This
/// neither creates a translated executable body nor issues persistent IDs.
pub(crate) fn bind_first_callable_registered_program(
    program: &mut CanonProgram, context: &crate::parser::RegisteredFirstCallableContext,
) -> Result<(), ParseError> {
    let registry = crate::ddl::FIRST_CALLABLE_JA_REGISTRATION;
    let binding = crate::ddl::bind_first_callable_ja_declaration(
        &context.original, registry.language_profile_identity, registry.registration_revision,
    ).map_err(|error| ParseError { span: error.span, message: format!("{}: {}", error.code, error.message) })?;
    let original = binding.callable(registry.callable_name).unwrap();
    let fail = |span, message: &str| ParseError { span, message: message.into() };
    let native_entry=context.activation.is_some() && program.root_stmts.is_empty() && program.items.len()==1;
    if !native_entry && (!program.items.is_empty() || program.root_stmts.len() != 1) {
        return Err(fail(Span::new(0, program.origin.source.len()),
            "E_MULTILANG_FIRST_SCOPE: 첫 범위는 원본 함수를 사용하는 식·값 정의·명시적 결과 기록 하나입니다"));
    }
    fn expression(
        expr: &mut Expr, binding: &crate::ddl::FirstCallableJaDeclarationBinding<'_>,
    ) -> Result<(), ParseError> {
        let registry = crate::ddl::FIRST_CALLABLE_JA_REGISTRATION;
        match &mut expr.kind {
            ExprKind::Call { func, args } => {
                for arg in args.iter_mut() { expression(&mut arg.expr, binding)?; }
                if func == registry.callable_name {
                    let original = binding.callable(func).unwrap();
                    *func = original.canonical_name.clone();
                    for arg in args.iter_mut() {
                        if let Some(pin) = &mut arg.resolved_pin {
                            let original_pin = binding.pin(pin).ok_or_else(|| ParseError {
                                span: arg.span, message: "E_MULTILANG_PIN_UNREGISTERED: 未登録の引数名です".into(),
                            })?;
                            *pin = original_pin.pin_name.clone();
                        }
                        if let Some(particle) = &mut arg.josa {
                            let index = registry.pin_particles.iter().position(|registered| *registered == particle)
                                .ok_or_else(|| ParseError { span: arg.span, message: "E_MULTILANG_PARTICLE_UNREGISTERED".into() })?;
                            *particle = original.params[index].josa_list[0].clone();
                        }
                    }
                } else if func == registry.rational_type_name {
                    let TypeRef::Named(original_type) = binding.result_type(func).unwrap() else {
                        return Err(ParseError { span: expr.span, message: "E_MULTILANG_TYPE_SUPPLY_REQUIRED".into() });
                    };
                    *func = original_type.clone();
                } else {
                    return Err(ParseError { span: expr.span, message: "E_MULTILANG_CALL_UNREGISTERED: 未登録の呼び出しです".into() });
                }
            }
            ExprKind::Literal(_) | ExprKind::Var(_) => {}
            ExprKind::Infix { left, right, .. } => {
                expression(left, binding)?; expression(right, binding)?;
            }
            _ => return Err(ParseError { span: expr.span, message: "E_MULTILANG_EXPRESSION_UNSUPPORTED".into() }),
        }
        Ok(())
    }
    if native_entry {
        let TopLevelItem::SeedDef(seed)=&mut program.items[0];
        if seed.seed_kind!=SeedKind::Umjikssi||!seed.params.is_empty()||!seed.type_params.is_empty()
            ||seed.canonical_name==original.canonical_name||seed.canonical_name==registry.callable_name
            ||!seed.alternate_forms.is_empty(){return Err(fail(seed.span,"E_MULTILANG_NATIVE_ENTRY_SCOPE"));}
        let body=seed.body.as_mut().ok_or_else(||fail(seed.span,"E_MULTILANG_NATIVE_ENTRY_BODY_REQUIRED"))?;
        if body.stmts.len()!=1{return Err(fail(seed.span,"E_MULTILANG_NATIVE_ENTRY_SCOPE"));}
        match &mut body.stmts[0]{
            Stmt::Show{expr,..}=>expression(expr,&binding)?,
            _=>return Err(fail(seed.span,"E_MULTILANG_NATIVE_ENTRY_SCOPE")),
        }
    }else {match &mut program.root_stmts[0] {
        Stmt::Definition { name, type_ref, value, reaction, span, .. } => {
            if !registry.pin_names.contains(&name.as_str()) || reaction.is_some() {
                return Err(fail(*span, "E_MULTILANG_FIRST_BINDER_UNSUPPORTED"));
            }
            match type_ref {
                TypeRef::Named(name) if name == registry.rational_type_name => {
                    *type_ref = original.result_type.as_ref().unwrap().clone();
                }
                TypeRef::Infer => {}
                _ => return Err(fail(*span, "E_MULTILANG_TYPE_UNREGISTERED")),
            }
            expression(value, &binding)?;
        }
        Stmt::Expr { expr, .. } => expression(expr, &binding)?,
        Stmt::Mutate { target, value, deferred, keep_on_failure, span, .. } => {
            if *deferred || keep_on_failure.is_some() ||
                !matches!(&target.kind, ExprKind::Var(name) if registry.pin_names.contains(&name.as_str())) {
                return Err(fail(*span, "E_MULTILANG_FIRST_BINDER_UNSUPPORTED"));
            }
            expression(value, &binding)?;
        }
        _ => return Err(fail(Span::new(0, program.origin.source.len()), "E_MULTILANG_STATEMENT_UNSUPPORTED")),
    }
    }
    // Only the actual original body is supplied. DDL has body=None. The
    // compiler context retains its distinct source owner for diagnostics.
    program.items.push(TopLevelItem::SeedDef(original.clone()));
    Ok(())
}

/// Format only the authored caller, through the existing N1 printer, and
/// re-resolve it against the same immutable context. Imported original bodies
/// are not emitted as Japanese definitions or mixed-language canonical text.
pub fn canonicalize_first_callable_registered_source(
    program: &CanonProgram, context: &std::sync::Arc<crate::parser::RegisteredFirstCallableContext>,
) -> Result<String, ParseError> {
    let registry = crate::ddl::FIRST_CALLABLE_JA_REGISTRATION;
    let binding = crate::ddl::bind_first_callable_ja_declaration(&context.original,
        registry.language_profile_identity, registry.registration_revision)
        .map_err(|e| ParseError { span: e.span, message: format!("{}: {}", e.code, e.message) })?;
    let original = binding.callable(registry.callable_name).unwrap();
    fn expression(expr: &mut Expr, original: &SeedDef) -> Result<(), ParseError> {
        let registry = crate::ddl::FIRST_CALLABLE_JA_REGISTRATION;
        match &mut expr.kind {
            ExprKind::Call { func, args } => {
                for arg in args.iter_mut() { expression(&mut arg.expr, original)?; }
                if func == &original.canonical_name {
                    *func = registry.callable_name.into();
                    for arg in args {
                        if let Some(pin) = &mut arg.resolved_pin {
                            let index = original.params.iter().position(|p| &p.pin_name == pin)
                                .ok_or_else(|| ParseError { span: arg.span, message: "E_MULTILANG_CANON_PIN_BINDING".into() })?;
                            *pin = registry.pin_names[index].into();
                        }
                        if let Some(particle) = &mut arg.josa {
                            let index = original.params.iter().position(|p| p.josa_list.contains(particle))
                                .ok_or_else(|| ParseError { span: arg.span, message: "E_MULTILANG_CANON_PARTICLE_BINDING".into() })?;
                            *particle = registry.pin_particles[index].into();
                        }
                    }
                } else if matches!(&original.result_type, Some(TypeRef::Named(name)) if name == func) {
                    *func = registry.rational_type_name.into();
                } else {
                    return Err(ParseError { span: expr.span, message: "E_MULTILANG_CANON_CALL_BINDING".into() });
                }
            }
            ExprKind::Infix { left, right, .. } => { expression(left, original)?; expression(right, original)?; }
            ExprKind::Literal(_) | ExprKind::Var(_) => {}
            _ => return Err(ParseError { span: expr.span, message: "E_MULTILANG_CANON_EXPRESSION".into() }),
        }
        Ok(())
    }
    fn shape(stmt: &Stmt) -> Result<String, ParseError> {
        let expr = crate::normalizer::normalize_expression_identity;
        Ok(match stmt {
            Stmt::Definition { name, type_ref, value, .. } => format!("definition:{name}:{type_ref:?}:{}", expr(value)),
            Stmt::Mutate { target, value, deferred, keep_on_failure, .. } => {
                let kind = if keep_on_failure.is_some() { "conditional-record" } else { "record" };
                format!("{kind}:{deferred}:{}:{}", expr(target), expr(value))
            }
            Stmt::Expr { expr: value, .. } => format!("expression:{}", expr(value)),
            _ => return Err(ParseError { span: Span::new(0, 0), message: "E_MULTILANG_CANON_STATEMENT".into() }),
        })
    }
    if program.root_stmts.is_empty() && context.activation.is_some() {
        let mut view=program.clone();
        view.items.retain(|TopLevelItem::SeedDef(seed)|seed.canonical_name!=original.canonical_name);
        if view.items.len()!=1{return Err(ParseError{span:Span::new(0,0),message:"E_MULTILANG_NATIVE_ENTRY_SCOPE".into()});}
        let TopLevelItem::SeedDef(seed)=&mut view.items[0];
        let body=seed.body.as_mut().ok_or_else(||ParseError{span:seed.span,message:"E_MULTILANG_NATIVE_ENTRY_BODY_REQUIRED".into()})?;
        if let [Stmt::Show{expr,..}]=body.stmts.as_mut_slice(){expression(expr,original)?;}else{return Err(ParseError{span:seed.span,message:"E_MULTILANG_NATIVE_ENTRY_SCOPE".into()});}
        let activation=context.activation.as_ref().unwrap();
        let directive_context=crate::module_directive::ModuleDirectiveContext::default().with_known_imports([activation.binding.target.clone()]);
        let (mut document,_)=crate::module_directive::first_callable_module_tokens(&program.origin.source,&program.origin.file_path,&directive_context,context)?;
        document.declaration_source.clear();
        if let Some(request)=document.imports.as_mut().and_then(|r|r.translation.as_mut()){
            request.target_language=activation.profile.canonical_name().into();request.target_version=activation.profile.version().into();
        }
        let text=format!("{}{}",crate::module_directive::canonicalize_module_directive_document(&document),crate::normalize(&view,crate::NormalizationLevel::N1));
        let reparsed=crate::parser::Parser::parse_with_first_callable_context(&text,&program.origin.file_path,context.clone())?;
        if crate::normalize(&reparsed,crate::NormalizationLevel::N1)!=crate::normalize(program,crate::NormalizationLevel::N1){eprintln!("SOURCE={text:?} BASE={:?} REPARSED={:?}", crate::normalize(program,crate::NormalizationLevel::N1), crate::normalize(&reparsed,crate::NormalizationLevel::N1));return Err(ParseError{span:Span::new(0,text.len()),message:"E_MULTILANG_CANON_BINDING_CHANGED".into()});}
        return Ok(text);
    }
    let before = program.root_stmts.first().ok_or_else(|| ParseError { span: Span::new(0, 0), message: "E_MULTILANG_CANON_EMPTY".into() })?;
    let before = shape(before)?;
    let mut view = program.clone();
    view.items.clear();
    match &mut view.root_stmts[0] {
        Stmt::Definition { type_ref, value, .. } => {
            if *type_ref != TypeRef::Infer { *type_ref = TypeRef::Named(registry.rational_type_name.into()); }
            expression(value, original)?;
        }
        Stmt::Mutate { value, .. } => expression(value, original)?,
        Stmt::Expr { expr, .. } => expression(expr, original)?,
        _ => return Err(ParseError { span: Span::new(0, 0), message: "E_MULTILANG_CANON_STATEMENT".into() }),
    }
    let header=if let Some(activation)=&context.activation {
        let directive_context=crate::module_directive::ModuleDirectiveContext::default().with_known_imports([activation.binding.target.clone()]);
        let (mut document,_)=crate::module_directive::first_callable_module_tokens(&program.origin.source,&program.origin.file_path,&directive_context,context)?;
        document.declaration_source.clear();
        if let Some(request)=document.imports.as_mut().and_then(|record|record.translation.as_mut()){
            request.target_language=activation.profile.canonical_name().into();request.target_version=activation.profile.version().into();
        }
        crate::module_directive::canonicalize_module_directive_document(&document)
    } else {"#!日本語\n".into()};
    let text = format!("{}{}",header, crate::normalize(&view, crate::NormalizationLevel::N1));
    let reparsed = crate::parser::Parser::parse_with_first_callable_context(&text, &program.origin.file_path, context.clone())?;
    if reparsed.root_stmts.len() != 1 || shape(&reparsed.root_stmts[0])? != before {
        return Err(ParseError { span: Span::new(0, program.origin.source.len()), message: "E_MULTILANG_CANON_BINDING_CHANGED".into() });
    }
    Ok(text)
}

pub(crate) fn bind_public_callable_registered_program(program:&mut CanonProgram,context:&crate::parser::RegisteredPublicCallableContext,module:bool)->Result<(),ParseError>{
    public_callable_caller_expressions(
        &mut program.items, &mut program.root_stmts, &program.origin.authored_pin_label_spans,
        context, false, module, "有理数", Some(PublicCallLocations {
            names: &program.origin.authored_call_name_spans,
            particles: &program.origin.authored_particle_spans,
            source: &program.origin.source,
            sites: &mut program.origin.registered_public_sites,
        }),
    )?;
    let conflicts = |candidate: &SeedDef| program.items.iter().any(|TopLevelItem::SeedDef(seed)|
        seed.canonical_name == candidate.canonical_name || seed.alternate_forms.contains(&candidate.canonical_name));
    if let Some(candidate) = context.private_callables.iter().find(|seed| conflicts(seed)) {
        return Err(ParseError { span: candidate.span, message: "E_MULTILANG_LINKED_DEFINITION_COLLISION".into() });
    }
    for binding in &context.bindings{program.items.push(TopLevelItem::SeedDef(binding.original.clone()));}
    program.items.extend(context.private_callables.iter().cloned().map(TopLevelItem::SeedDef));
    Ok(())
}
/// Reuse the registered projection only for the linked seed whose exact bytes
/// and original module range were verified by the project linker.
pub fn bind_linked_public_callable_seed(
    program: &mut CanonProgram,
    seed_span: Span,
    context: &crate::parser::RegisteredPublicCallableContext,
) -> Result<(), ParseError> {
    let error = |message: &str| ParseError { span: seed_span, message: message.into() };
    if !context.private_callables.is_empty() {
        return Err(error("E_MULTILANG_LINKED_PRIVATE_CALLABLE_SCOPE"));
    }
    let mut target = None;
    for (index, TopLevelItem::SeedDef(seed)) in program.items.iter().enumerate() {
        if seed.span == seed_span && target.replace(index).is_some() {
            return Err(error("E_MULTILANG_LINKED_SOURCE_SITE_MISMATCH"));
        }
    }
    let index = target.ok_or_else(|| error("E_MULTILANG_LINKED_SOURCE_SITE_MISMATCH"))?;
    let syntax = context.consumer_j1().ok_or_else(|| error("E_J1_PROFILE_REQUIRED"))?;
    let tokens = Lexer::with_j1_profile(&program.origin.source, syntax)
        .and_then(|mut lexer| lexer.tokenize())
        .map_err(|failure| {
            let width = program.origin.source.get(failure.pos..)
                .and_then(|tail| tail.chars().next()).map_or(0, char::len_utf8);
            ParseError { span: Span::new(failure.pos, failure.pos + width), message: failure.message }
        })?;
    let mut linked_context = context.clone();
    for (index, binding) in linked_context.bindings.iter_mut().enumerate() {
        let address = format!("__ddn_public_{}", index);
        // A runtime address is never a source-level alias. In particular, a
        // caller cannot guess a name to bypass the explicit registered pins.
        if tokens.iter().any(|token| {
            !matches!(token.kind, TokenKind::StringLit(_) | TokenKind::BytesLit(_))
                && token.raw.contains(&address)
        }) || program.items.iter().any(|TopLevelItem::SeedDef(seed)| {
                seed.canonical_name == address || seed.alternate_forms.contains(&address)
            })
        {
            return Err(error("E_MULTILANG_LINKED_DEFINITION_COLLISION"));
        }
        let seed = &mut binding.original;
        let statements = seed.body.as_mut().map(|body| body.stmts.as_mut_slice())
            .ok_or_else(|| error("E_MULTILANG_LINKED_SOURCE_SITE_MISMATCH"))?;
        match statements {
            [Stmt::Return { .. }] => {}
            [Stmt::Mutate { target, deferred: false, .. }] => match &mut target.kind {
                ExprKind::Var(name) if *name == seed.canonical_name => *name = address.clone(),
                _ => return Err(error("E_MULTILANG_LINKED_SOURCE_SITE_MISMATCH")),
            },
            _ => return Err(error("E_MULTILANG_LINKED_SOURCE_SITE_MISMATCH")),
        }
        seed.canonical_name = address;
        seed.alternate_forms.clear();
    }
    let mut seed = program.items[index].clone();
    public_callable_caller_expressions(
        std::slice::from_mut(&mut seed), &mut [], &program.origin.authored_pin_label_spans,
        &linked_context, false, true, "나눔수", None,
    )?;
    program.items[index] = seed;
    program.items.extend(linked_context.bindings.into_iter().map(|binding| TopLevelItem::SeedDef(binding.original)));
    Ok(())
}

struct PublicCallLocations<'a> {
    names: &'a HashMap<NodeId, Span>,
    particles: &'a HashMap<NodeId, Span>,
    source: &'a str,
    sites: &'a mut Vec<RegisteredPublicCallSite>,
}

struct J1BuiltinCallScope {
    public: HashSet<&'static str>,
    declared: HashSet<String>,
}

/// A selected J1 profile can project only an exact registered basic signature.
/// This preserves the argument node and authored value evaluation order.
pub(crate) fn project_j1_basic_call(
    row: &crate::j1_basic_registration::J1BasicCallable,
    func: &mut String,
    args: &mut [ArgBinding],
    span: Span,
) -> Result<(), ParseError> {
    if !crate::j1_basic_registration::j1_basic_registry_valid() {
        return Err(ParseError { span, message: "E_DDL_PUBLIC_PROJECTION: 登録元の関数と引数の定義が一致しません".into() });
    }
    if crate::j1_basic_registration::j1_basic_positional_only(row) {
        if let Some(argument) = args.iter().find(|arg| arg.resolved_pin.is_some() || arg.josa.is_some()) {
            return Err(ParseError { span: argument.span, message: "E_MULTILANG_PIN_UNREGISTERED: この関数は位置引数を使います".into() });
        }
        *func = row.original.into();
        return Ok(());
    }
    let named = args.iter().any(|argument| argument.resolved_pin.is_some());
    // The list overload is positional. The two-number contract still owns
    // the named pins, and the numeric checker validates the list itself.
    if !named && args.len() == 1 && args[0].josa.is_none()
        && matches!(row.original, "최솟값" | "최댓값")
        && crate::stdlib::list_extrema_function_sigs().iter()
            .any(|sig| sig.name == row.original && sig.params == ["차림"])
    {
        *func = row.original.into();
        return Ok(());
    }
    let rounding = row.original == "반올림";
    let optional_tail = crate::j1_basic_registration::j1_basic_has_optional_tail(row);
    if (!optional_tail && args.len() != row.pins.len())
        || (optional_tail && (args.is_empty() || args.len() > row.pins.len()))
        || (rounding && !named && args.len() != 1) {
        return Err(ParseError { span, message: format!("E_MULTILANG_PIN_UNREGISTERED: 引数を{}個指定してください", row.pins.len()) });
    }
    let mut seen = HashSet::new();
    for argument in args.iter_mut() {
        if argument.josa.is_some() {
            return Err(ParseError { span: argument.span, message: "E_MULTILANG_PIN_UNREGISTERED: 未登録の助詞です".into() });
        }
        if !named { continue; }
        let original = argument.resolved_pin.as_deref().and_then(|pin|
            row.pins.iter().find(|(surface, _)| *surface == pin).map(|(_, original)| *original));
        let Some(original) = original.filter(|pin| seen.insert(*pin)) else {
            return Err(ParseError { span: argument.span, message: "E_MULTILANG_PIN_UNREGISTERED: 引数名が未登録、重複または不足しています".into() });
        };
        argument.resolved_pin = Some(original.into());
    }
    if named && optional_tail && !seen.contains(row.pins[0].1) {
        return Err(ParseError { span, message: format!("E_CALL_REQUIRED_PIN_MISSING: {}の引数が必要です", row.pins[0].0) });
    }
    if named {
        // Parser::parsed_source_call already recorded the argument node IDs
        // in authored order. Only the callable's parameter slots are sorted.
        args.sort_by_key(|argument| row.pins.iter().position(|(_, original)|
            argument.resolved_pin.as_deref() == Some(*original)).expect("checked registered pin"));
    } else if crate::j1_basic_registration::j1_basic_uses_vc17(row) {
        // A projected overload retains its immutable VC17 pin owner even
        // when the authored arguments use positional spelling.
        for (argument, (_, original)) in args.iter_mut().zip(row.pins) {
            argument.resolved_pin = Some((*original).into());
        }
    }
    *func = row.original.into();
    Ok(())
}

impl J1BuiltinCallScope {
    fn canonical(&self, spelling: &str) -> Option<&str> {
        let name = crate::stdlib::canonicalize_stdlib_alias(spelling);
        self.public.get(name).copied()
    }

    fn declaration_conflicts(&self, spelling: &str, canonical: &str) -> bool {
        self.declared.contains(spelling) || self.declared.contains(canonical)
    }
}

fn public_callable_caller_expressions(
    items: &mut [TopLevelItem], root_stmts: &mut [Stmt], pin_labels: &HashMap<NodeId, Span>,
    context: &crate::parser::RegisteredPublicCallableContext, reverse: bool, module: bool, rational_constructor: &str, mut locations: Option<PublicCallLocations<'_>>,
) -> Result<(), ParseError> {
    let builtin_scope = (!reverse && context.activation.is_some() && context.consumer_j1().is_some())
        .then(|| J1BuiltinCallScope {
            public: minimal_stdlib_sigs().into_iter().map(|signature| signature.name).collect(),
            declared: items.iter().map(|TopLevelItem::SeedDef(seed)| seed)
                .chain(context.bindings.iter().map(|binding| &binding.original))
                .chain(&context.private_callables)
                .flat_map(SeedDef::callable_surface_names)
                .collect(),
        });

    fn expression(expr:&mut Expr,context:&crate::parser::RegisteredPublicCallableContext,reverse:bool,pin_labels:&HashMap<NodeId,Span>,rational_constructor:&str, locations:&mut Option<PublicCallLocations<'_>>, builtin_scope: Option<&J1BuiltinCallScope>)->Result<(),ParseError>{
        let fail=|span,message:&str|ParseError{span,message:message.into()};
        match &mut expr.kind{
            ExprKind::Call{func,args}=>{
                for arg in args.iter_mut(){expression(&mut arg.expr,context,reverse,pin_labels,rational_constructor,locations,builtin_scope)?;}
                if func==rational_constructor && (reverse || builtin_scope.is_none() || func != "有理数") {
                    *func=if reverse{"有理数"}else{"나눔수"}.into();
                    return Ok(());
                }
                let (surface_name, explicit_import) = if reverse {
                    (Some(func.as_str()), false)
                } else if let Some((alias, name)) = func.split_once('.') {
                    let selected = context.activation.as_ref()
                        .is_some_and(|activation| activation.local_name == alias);
                    (selected.then_some(name), selected)
                } else {
                    (Some(func.as_str()), false)
                };
                let matches = context.profile.surfaces().iter().filter_map(|surface| {
                    let binding = context.bindings.iter()
                        .find(|binding| binding.definition == surface.identity)?;
                    let name = if reverse { &binding.original.canonical_name } else { &surface.surface };
                    (Some(name.as_str()) == surface_name).then_some((surface, binding))
                }).collect::<Vec<_>>();
                if let Some(scope) = builtin_scope.filter(|_| !explicit_import && crate::j1_basic_registration::has_j1_basic_callable(func))
                {
                    let name_span = locations.as_ref().and_then(|sites| sites.names.get(&expr.id))
                        .copied().unwrap_or(expr.span);
                    let row = crate::j1_basic_registration::j1_basic_callable(func, args).ok_or_else(||
                        fail(name_span, "E_MULTILANG_CALL_OWNER_CONFLICT: 引数名を明示して呼び出し先を指定してください"))?;
                    let canonical = crate::stdlib::canonicalize_stdlib_alias(row.original);
                    let imported_owner_conflict = canonical.split_once('.').is_some_and(|(root, _)|
                        context.activation.as_ref().is_some_and(|binding| binding.local_name == root));
                    if !matches.is_empty() || imported_owner_conflict
                        || scope.declaration_conflicts(func, row.original)
                        || scope.declaration_conflicts(func, canonical) {
                        return Err(fail(name_span, "E_MULTILANG_CALL_OWNER_CONFLICT: 呼び出し先が重複しています"));
                    }
                    return project_j1_basic_call(row, func, args, expr.span);
                }
                if let Some((scope, name)) = builtin_scope
                    .and_then(|scope| scope.canonical(func).map(|name| (scope, name)))
                {
                    if !matches.is_empty() || scope.declaration_conflicts(func, name) {
                        let span = locations.as_ref().and_then(|sites| sites.names.get(&expr.id))
                            .copied().unwrap_or(expr.span);
                        return Err(fail(span, "E_MULTILANG_CALL_OWNER_CONFLICT: 呼び出し先が重複しています"));
                    }
                    if !explicit_import {
                        // Preserve the original spelling and argument bindings for the
                        // ordinary parser and checker. There is no projected DDL call here.
                        return Ok(());
                    }
                }
                let [(surface, binding)] = matches.as_slice() else {
                    return Err(fail(expr.span, "E_MULTILANG_CALL_UNREGISTERED"));
                };
                if let Some(locations) = locations.as_mut() {
                    if let Some(&span) = locations.names.get(&expr.id) {
                        locations.sites.push(RegisteredPublicCallSite { span, definition: binding.definition.clone(), pin: None });
                    }
                }
                *func = if !reverse {
                    binding.original.canonical_name.clone()
                } else if args.iter().any(|arg| arg.josa.is_some() && arg.binding_reason == BindingReason::Dictionary) {
                    let activation = context.activation.as_ref()
                        .ok_or_else(||fail(expr.span,"E_DDL_ACTIVATION_REQUIRED"))?;
                    format!("{}.{}", activation.local_name, surface.surface)
                } else {
                    surface.surface.clone()
                };
                let mut named_pins = HashSet::new();
                let mut duplicate_pin = None;
                for arg in args{
                    let had_named_pin = arg.resolved_pin.is_some();
                    if let Some(name)=&mut arg.resolved_pin{
                        let candidates=surface.pins.iter().enumerate().filter(|(index,pin)|if reverse{binding.original.params[*index].pin_name==*name}else{pin.surface==*name}).collect::<Vec<_>>();
                        if candidates.len()!=1{return Err(fail(pin_labels.get(&arg.id).copied().unwrap_or(arg.span),"E_MULTILANG_PIN_UNREGISTERED"));}
                        let (index,pin)=candidates[0];
                        if !reverse && !named_pins.insert(index) && duplicate_pin.is_none() {
                            duplicate_pin = Some(ParseError {
                                span: pin_labels.get(&arg.id).copied().unwrap_or(arg.span),
                                message: format!("핀 '{}'에 인자가 중복되었습니다", name),
                            });
                        }
                        if let Some(locations) = locations.as_mut() {
                            if let Some(&span) = pin_labels.get(&arg.id) {
                                locations.sites.push(RegisteredPublicCallSite {
                                    span, definition: binding.definition.clone(), pin: Some(pin.identity.clone()),
                                });
                            }
                        }
                        *name=if reverse{pin.surface.clone()}else{binding.original.params[index].pin_name.clone()};
                    }
                    if let Some(particle)=&mut arg.josa{
                        let candidates=surface.pins.iter().enumerate().filter(|(index,pin)|if reverse{binding.original.params[*index].josa_list.contains(particle)}else{pin.particle==*particle}).collect::<Vec<_>>();
                        if candidates.len() != 1 {
                            let span = locations.as_ref().and_then(|locations| {
                                let span = *locations.particles.get(&arg.id)?;
                                (locations.source.get(span.start..span.end) == Some(particle.as_str())).then_some(span)
                            }).unwrap_or(arg.span);
                            let code = if candidates.is_empty() && !reverse {
                                "E_MULTILANG_PARTICLE_UNREGISTERED"
                            } else {
                                "E_MULTILANG_PARTICLE_AMBIGUOUS"
                            };
                            return Err(fail(span, code));
                        }
                        let (index, pin) = candidates[0];
                        let original = &binding.original.params[index];
                        if reverse {
                            *particle = pin.particle.clone();
                        } else if let Some(original_particle) = original.josa_list.first() {
                            *particle = original_particle.clone();
                        } else if context.activation.is_some() {
                            // The installed DDL already resolved this particle to a unique pin.
                            // Use that pin when the original only has an explicit name.
                            if arg.resolved_pin.as_deref().is_some_and(|name| name != original.pin_name) {
                                return Err(fail(arg.span, "E_MULTILANG_CANON_BINDING_CHANGED"));
                            }
                            if !had_named_pin && !named_pins.insert(index) && duplicate_pin.is_none() {
                                duplicate_pin = Some(fail(arg.span, &format!(
                                    "핀 '{}'에 인자가 중복되었습니다", original.pin_name
                                )));
                            }
                            arg.resolved_pin = Some(original.pin_name.clone());
                            arg.josa = None;
                            arg.binding_reason = BindingReason::UserFixed;
                        } else {
                            return Err(fail(arg.span, "E_MULTILANG_PARTICLE_SUPPLY_REQUIRED"));
                        }
                        if reverse && arg.binding_reason == BindingReason::Dictionary {
                            // The detached rendering view has no declarations for
                            // the projected callable. Keep the particle instead of
                            // falling back to explicit pin syntax in that view.
                            if arg.resolved_pin.as_deref().is_some_and(|name| name != pin.surface) {
                                return Err(fail(arg.span,"E_MULTILANG_CANON_BINDING_CHANGED"));
                            }
                            arg.resolved_pin = None;
                        }
                    }
                }
                if let Some(error) = duplicate_pin {
                    return Err(error);
                }
            }
            ExprKind::Infix{left,right,..}=>{expression(left,context,reverse,pin_labels,rational_constructor,locations,builtin_scope)?;expression(right,context,reverse,pin_labels,rational_constructor,locations,builtin_scope)?;}
            ExprKind::TupleConstructor { elements } | ExprKind::CollectionConstructor { elements } => {
                for element in elements {
                    expression(element, context, reverse, pin_labels, rational_constructor, locations,builtin_scope)?;
                }
            }
            ExprKind::SeedLiteral { body, .. } => {
                expression(body, context, reverse, pin_labels, rational_constructor, locations,builtin_scope)?;
            }
            ExprKind::Literal(_)|ExprKind::Var(_)=>{},
            // An authored formula literal contains text and a dialect, not
            // executable argument expressions. The ordinary math engine
            // retains validation and evaluation for its original owner.
            ExprKind::Formula(_) if !reverse && builtin_scope.is_some() => {},
            _=>return Err(fail(expr.span,"E_MULTILANG_EXPRESSION_UNSUPPORTED")),
        }Ok(())
    }
    fn statements(stmts:&mut [Stmt],context:&crate::parser::RegisteredPublicCallableContext,reverse:bool,pin_labels:&HashMap<NodeId,Span>,rational_constructor:&str, locations:&mut Option<PublicCallLocations<'_>>, builtin_scope: Option<&J1BuiltinCallScope>)->Result<(),ParseError>{
        if stmts.is_empty()||stmts.len()>128{return Err(ParseError{span:Span::new(0,0),message:"E_MULTILANG_PUBLIC_CALLER_SCOPE".into()});}
        for stmt in stmts {
            let value = match stmt {
                Stmt::Show { expr, .. } | Stmt::Expr { expr, .. } => expr,
                Stmt::Definition { value, reaction: None, .. } if context.activation.is_some() => value,
                _ => return Err(ParseError {
                    span: Span::new(0, 0),
                    message: "E_MULTILANG_PUBLIC_CALLER_SCOPE".into(),
                }),
            };
            expression(value, context, reverse, pin_labels, rational_constructor, locations,builtin_scope)?;
        }
        Ok(())
    }
    if items.is_empty(){return statements(root_stmts,context,reverse,pin_labels,rational_constructor,&mut locations,builtin_scope.as_ref());}
    if !root_stmts.is_empty() {
        return Err(ParseError { span: Span::new(0, 0), message: "E_MULTILANG_PUBLIC_CALLER_SCOPE".into() });
    }
    // A J1 consumer with an explicitly selected bundle may use ordinary
    // local result functions alongside its one entry. Other projection
    // and linked-module scopes retain the existing single-seed contract.
    let local_functions = items.len() > 1 && !module && !reverse && builtin_scope.is_some();
    if !local_functions {
        if let Some(TopLevelItem::SeedDef(extra)) = items.get(1) {
            return Err(ParseError { span: extra.span, message: "E_MULTILANG_PUBLIC_CALLER_SCOPE".into() });
        }
    } else if items.iter().filter(|TopLevelItem::SeedDef(seed)| seed.seed_kind == SeedKind::Umjikssi).count() != 1 {
        return Err(ParseError { span: Span::new(0, 0), message: "E_MULTILANG_PUBLIC_CALLER_SCOPE".into() });
    }
    for TopLevelItem::SeedDef(seed) in items {
        let module_function = module && !reverse && seed.seed_kind == SeedKind::Semssi;
        let local_function = local_functions && seed.seed_kind == SeedKind::Semssi;
        if !(seed.seed_kind == SeedKind::Umjikssi || module_function || local_function)
            || (!local_function && !seed.params.is_empty()) || !seed.alternate_forms.is_empty()
            || (local_function && (!seed.type_params.is_empty() || !seed.modifiers.is_empty() || seed.proof_header.is_some()))
            || context.bindings.iter().any(|binding| binding.original.canonical_name == seed.canonical_name)
            || context.profile.surfaces().iter().any(|surface| surface.surface == seed.canonical_name)
        {
            return Err(ParseError { span: seed.span, message: "E_MULTILANG_PUBLIC_ENTRY_SCOPE".into() });
        }
        let body = seed.body.as_mut().ok_or_else(|| ParseError { span: seed.span, message: "E_MULTILANG_PUBLIC_ENTRY_BODY_REQUIRED".into() })?;
        if module_function || local_function {
            let [statement] = body.stmts.as_mut_slice() else {
                return Err(ParseError { span: seed.span, message: "E_MULTILANG_PUBLIC_CALLER_SCOPE".into() });
            };
            let value = match statement {
                Stmt::Return { value, .. } => value,
                Stmt::Mutate { target, value, deferred, keep_on_failure, .. }
                    if (!local_function || (!*deferred && keep_on_failure.is_none()))
                        && matches!(&target.kind, ExprKind::Var(name) if name == &seed.canonical_name) => value,
                _ => return Err(ParseError { span: seed.span, message: "E_MULTILANG_PUBLIC_CALLER_SCOPE".into() }),
            };
            expression(value, context, false, pin_labels, rational_constructor, &mut locations, builtin_scope.as_ref())?;
        } else {
            statements(&mut body.stmts, context, reverse, pin_labels, rational_constructor, &mut locations, builtin_scope.as_ref())?;
        }
    }
    Ok(())
}
pub fn canonicalize_public_callable_registered_source(program:&CanonProgram,context:&std::sync::Arc<crate::parser::RegisteredPublicCallableContext>)->Result<String,ParseError>{
    if context.consumer_j1().is_some() {
        // The J1 frontdoor preserves authored bytes. Revalidate that exact
        // source rather than emitting a Korean spelling as Japanese source.
        let source=&program.origin.source;
        let mut reparsed=crate::parser::Parser::parse_with_public_callable_context(source,&program.origin.file_path,context.clone())?;
        canonicalize(&mut reparsed)?;
        if crate::normalize(&reparsed,crate::NormalizationLevel::N1)!=crate::normalize(program,crate::NormalizationLevel::N1){
            return Err(ParseError{span:Span::new(0,source.len()),message:"E_MULTILANG_CANON_BINDING_CHANGED".into()});
        }
        return Ok(source.clone());
    }
    let mut view=program.clone();
    view.items.retain(|TopLevelItem::SeedDef(seed)| !context.is_original_callable(seed.id));
    public_callable_caller_expressions(
        &mut view.items, &mut view.root_stmts, &view.origin.authored_pin_label_spans,
        context, true, false, "나눔수", None,
    )?;
    let activation=context.activation.as_ref().ok_or_else(||ParseError{span:Span::new(0,0),message:"E_DDL_ACTIVATION_REQUIRED".into()})?;
    let directive_context=crate::module_directive::ModuleDirectiveContext::default().with_known_imports([activation.target.clone()]);
    let (mut document,_)=crate::module_directive::public_callable_module_tokens(&program.origin.source,&program.origin.file_path,&directive_context,context)?;
    document.declaration_source.clear();
    let body = crate::normalizer::Normalizer::normalize_reparseable_source(&view, crate::NormalizationLevel::N1);
    let text = format!("{}{}", crate::module_directive::canonicalize_module_directive_document(&document), body);
    let mut reparsed=crate::parser::Parser::parse_with_public_callable_context(&text,&program.origin.file_path,context.clone())?;
    canonicalize(&mut reparsed)?;
    if crate::normalize(&reparsed,crate::NormalizationLevel::N1)!=crate::normalize(program,crate::NormalizationLevel::N1){return Err(ParseError{span:Span::new(0,text.len()),message:"E_MULTILANG_CANON_BINDING_CHANGED".into()});}
    Ok(text)
}

pub struct LintWarning {
    pub code: &'static str,
    pub span: Span,
    pub message: String,
}

pub struct CanonicalizeReport {
    pub warnings: Vec<LintWarning>,
}

#[derive(Clone)]
struct CanonicalSeedContext {
    signatures:HashMap<String,Vec<ParamPin>>,
    declared_types:HashSet<String>,
    su_alias:bool,
    registered_sum_pins:Option<std::collections::BTreeMap<NodeId,[u8;32]>>,
}
impl std::ops::Deref for CanonicalSeedContext {
    type Target=HashMap<String,Vec<ParamPin>>;
    fn deref(&self)->&Self::Target {&self.signatures}
}

/// Canonical DDL Wave 1 presentation.  Section order is retained for humans;
/// stable identities are already registry-bound in the DDL AST and are not
/// derived from this order.
pub fn canonicalize_ddl_wave1(document: &DdlDocument) -> String {
    let mut sections = Vec::with_capacity(document.sections.len());
    for section in &document.sections {
        let header = match section.language_profile_identity.as_str() {
            "language-profile:ko" => "#!한국어",
            "language-profile:ja" => "#!日本語",
            _ => unreachable!("DDL parser admits only the Wave 1 exact registry"),
        };
        let projection = &section.projection;
        debug_assert!(matches!(
            projection.omitted_payload,
            OmittedPayload::ValueInitializer
        ));
        sections.push(format!(
            "{header}\n{}:{} :={{...}}.",
            projection.localized_name, projection.localized_type
        ));
    }
    format!("{}\n", sections.join("\n\n"))
}

pub fn canonicalize(program: &mut CanonProgram) -> Result<CanonicalizeReport, ParseError> {
    let mut warnings = Vec::new();
    for (span, code, message) in &program.origin.authored_advice {
        warnings.push(LintWarning { span: *span, code: *code, message: message.clone() });
    }
    for &span in &program.origin.shadowed_recovery_causes {
        warnings.push(LintWarning {
            code: "W_RECOVERY_CAUSE_SHADOW",
            span,
            message: "안되면 안에서 까닭은 이번 실패의 까닭입니다. 바깥의 같은 이름은 블록을 벗어나면 다시 읽을 수 있습니다".into(),
        });
    }
    let signatures = collect_seed_signatures(program);
    for item in &mut program.items {
        canonicalize_top_level_item(item, &signatures, &mut warnings)?;
    }
    for stmt in &mut program.root_stmts {
        canonicalize_stmt(stmt, &signatures, &mut warnings)?;
    }
    warnings.retain(|warning| warning.code != W_SPLIT_ARROW || authored_split_arrow(&program.origin.source, warning.span));
    let known_seeds = collect_known_seeds(program);
    let stdlib_names = collect_stdlib_names();
    let mut tailless = Vec::new();
    lint_tailless_calls(program, &known_seeds, &stdlib_names, &mut tailless);
    // RD-714 binds an authored `X기`/`X하기` call to the definition name itself,
    // so the resolved name no longer shows the tail. Judge the authored text.
    tailless.retain(|warning| !authored_call_has_tail(&program.origin.source, warning.span));
    warnings.extend(tailless);
    lint_deprecated_block_header_colon(program, &mut warnings);
    lint_redundant_top_level_chaebi_reassign(program, &mut warnings);
    Ok(CanonicalizeReport { warnings })
}

const W_SPLIT_ARROW: &str = "W_SPLIT_ARROW";
const W_CONDITION_CHAIN_OPEN: &str = "W_CONDITION_CHAIN_OPEN";
const W_LAW_STATED_ONLY: &str = "W_LAW_STATED_ONLY";

/// `(…)이면 … 아니면 (…)이면 …` whose last condition has no `아니면`. Every
/// link of one chain reaches the same last condition, so it is reported once.
fn lint_open_condition_chain(mut rest: Option<&Body>, warnings: &mut Vec<LintWarning>) {
    while let Some([Stmt::If { condition, else_body, else_is_chain, .. }]) = rest.map(|body| body.stmts.as_slice()) {
        if *else_is_chain {
            rest = else_body.as_ref();
            continue;
        }
        let span = condition.span;
        if else_body.is_none()
            && !warnings.iter().any(|warning| warning.code == W_CONDITION_CHAIN_OPEN && warning.span == span)
        {
            warnings.push(LintWarning {
                code: W_CONDITION_CHAIN_OPEN,
                span,
                message: "이어진 조건에 마지막 `아니면`이 없습니다. 어느 조건에도 맞지 않으면 아무 일도 하지 않습니다. 그래도 되면 끝에 `아니면 { }`을 적으세요.".to_string(),
            });
        }
        return;
    }
}

/// `이름 < - 5.` or `이름 < -5.`: the comparison starts the statement and a
/// spaced `-` follows its `<`. Only the authored text shows the spacing.
fn authored_split_arrow(source: &str, span: Span) -> bool {
    source.get(span.start..span.end)
        .and_then(|text| text.split_once('<'))
        .is_some_and(|(_, right)| right.starts_with([' ', '\t']) && right.trim_start().starts_with('-'))
        && !source[..span.start].trim_end().ends_with('(')
        // `(이름 < -5)이면` holds the comparison as its value, without a period.
        // The value may end with its own closing parentheses.
        && source[span.end..].trim_start_matches([')', ' ', '\t', '\r', '\n']).starts_with('.')
}

fn lint_deprecated_block_header_colon(program: &CanonProgram, warnings: &mut Vec<LintWarning>) {
    let Ok(tokens) = Lexer::new(&program.origin.source).tokenize() else {
        return;
    };
    if tokens.len() < 3 {
        return;
    }
    for idx in 0..(tokens.len() - 2) {
        if !matches!(tokens[idx + 1].kind, TokenKind::Colon) {
            continue;
        }
        if !matches!(tokens[idx + 2].kind, TokenKind::LBrace) {
            continue;
        }
        let is_deprecated_header = match &tokens[idx].kind {
            TokenKind::KwBanbok | TokenKind::KwDongan | TokenKind::KwDaehae | TokenKind::KwBeat => {
                true
            }
            TokenKind::Ident(name) | TokenKind::Josa(name) => {
                matches!(name.as_str(), "채비" | "설정" | "보개" | "모양" | "슬기")
            }
            _ => false,
        };
        if !is_deprecated_header {
            continue;
        }
        let keyword = tokens[idx].raw.trim();
        warnings.push(LintWarning {
            code: "W_BLOCK_HEADER_COLON_DEPRECATED",
            span: Span {
                start: tokens[idx].span.start,
                end: tokens[idx + 2].span.end,
            },
            message: format!(
                "블록 헤더의 `{keyword}:` 표기는 예정된 비권장입니다. `{keyword} {{` 표기로 전환하세요"
            ),
        });
    }
}

fn lint_redundant_top_level_chaebi_reassign(
    program: &CanonProgram,
    warnings: &mut Vec<LintWarning>,
) {
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        let Some(body) = &seed.body else {
            continue;
        };
        let mut declared_names = HashSet::new();
        for stmt in &body.stmts {
            match stmt {
                Stmt::DeclBlock { items, .. } => {
                    for item in items {
                        declared_names.insert(item.name.clone());
                    }
                }
                Stmt::Mutate { target, value, .. } => {
                    let ExprKind::Var(name) = &target.kind else {
                        continue;
                    };
                    if !declared_names.contains(name) {
                        continue;
                    }
                    if !is_redundant_top_level_chaebi_reassign_value(value) {
                        continue;
                    }
                    warnings.push(LintWarning {
                        code: "W_CHAEBI_REDUNDANT_TOP_REASSIGN",
                        span: target.span,
                        message: format!(
                            "`채비 {{}}`에서 이미 준비한 `{name}`{particle} 같은 최상위에서 다시 대입했습니다. 중복 준비가 아니면 일반 대입만 남기세요.",
                            particle = crate::name_particle(&name, "를")
                        ),
                    });
                }
                _ => {}
            }
        }
    }
}

fn is_redundant_top_level_chaebi_reassign_value(value: &Expr) -> bool {
    matches!(value.kind, ExprKind::Literal(_))
}

fn canonicalize_top_level_item(
    item: &mut TopLevelItem,
    signatures: &CanonicalSeedContext,
    warnings: &mut Vec<LintWarning>,
) -> Result<(), ParseError> {
    match item {
        TopLevelItem::SeedDef(seed) => canonicalize_seed_def(seed, signatures, warnings),
    }
}

fn canonicalize_seed_def(
    seed: &mut SeedDef,
    signatures: &CanonicalSeedContext,
    warnings: &mut Vec<LintWarning>,
) -> Result<(), ParseError> {
    canonicalize_ident(&mut seed.canonical_name, seed.span, warnings)?;
    for form in &mut seed.alternate_forms {
        canonicalize_ident(form, seed.span, warnings)?;
    }
    seed.alternate_forms.sort();
    if let SeedKind::Named(name) = &mut seed.seed_kind {
        canonicalize_ident(name, seed.span, warnings)?;
    }
    for param in &mut seed.params {
        canonicalize_ident(&mut param.pin_name, param.span, warnings)?;
        canonicalize_type_ref(&mut param.type_ref, param.span, warnings, signatures)?;
        if let Some(default_value) = &mut param.default_value {
            canonicalize_expr(default_value, signatures, warnings)?;
        }
    }
    if let Some(result_type) = &mut seed.result_type {
        canonicalize_type_ref(result_type, seed.span, warnings, signatures)?;
    }
    if let Some(body) = &mut seed.body {
        canonicalize_body(body, signatures, warnings)?;
    }
    Ok(())
}

fn canonicalize_body(
    body: &mut Body,
    signatures: &CanonicalSeedContext,
    warnings: &mut Vec<LintWarning>,
) -> Result<(), ParseError> {
    let mut scoped=signatures.clone();
    for statement in &body.stmts {
        if let Stmt::SumDefinition{name,..}=statement {scoped.declared_types.insert(name.clone());}
    }
    for stmt in &mut body.stmts {
        canonicalize_stmt(stmt, &scoped, warnings)?;
    }
    Ok(())
}

fn canonicalize_stmt(
    stmt: &mut Stmt,
    signatures: &CanonicalSeedContext,
    warnings: &mut Vec<LintWarning>,
) -> Result<(), ParseError> {
    match stmt {
        Stmt::SumDefinition { name, branches, span, .. } => {
            canonicalize_ident(name, *span, warnings)?;
            for branch in branches {
                canonicalize_ident(&mut branch.name, branch.span, warnings)?;
                for payload in &mut branch.payload {
                    canonicalize_ident(&mut payload.binder, payload.binder_span, warnings)?;
                    canonicalize_type_ref(&mut payload.type_ref, payload.binder_span, warnings, signatures)?;
                }
            }
        }
        Stmt::SumMatch { subject, arms, default_body, .. } => {
            canonicalize_expr(subject, signatures, warnings)?;
            for arm in arms {
                if let Some(kind)=&mut arm.applied_owner {
                    canonicalize_type_ref(kind,arm.span,warnings,signatures)?;
                    // This lookup key belongs to the current compilation.
                    // Canonical type aliases must update both projections;
                    // saved owner bytes are not processed by this path.
                    arm.owner=crate::sum_owner::resolve_applied_sum_owner(kind,arm.span)
                        .map_err(|message|ParseError{span:arm.span,message})?.key;
                }
                else {canonicalize_ident(&mut arm.owner, arm.span, warnings)?;}
                canonicalize_ident(&mut arm.branch, arm.span, warnings)?;
                for binder in &mut arm.binder {
                    canonicalize_ident(&mut binder.pin, binder.span, warnings)?;
                    if arm.recovery_pattern { continue; }
                    if let Some(order)=&signatures.registered_sum_pins {
                        let raw=order.get(&binder.id).filter(|raw|**raw!=[0;32]).ok_or_else(||ParseError{
                            span:binder.span,message:"E_SUM_PIN_IDENTITY_REQUIRED: 원문 받는자리의 검증된 등록 정체가 없습니다".into()})?;
                        binder.registered_pin_identity=Some(*raw);
                    }
                }
                canonicalize_body(&mut arm.body, signatures, warnings)?;
            }
            if let Some(body) = default_body {
                canonicalize_body(body, signatures, warnings)?;
            }
        }
        Stmt::DeclBlock { items, .. } => {
            for item in items {
                canonicalize_ident(&mut item.name, item.span, warnings)?;
                canonicalize_type_ref(&mut item.type_ref, item.span, warnings, signatures)?;
                if let Some(value) = &mut item.value {
                    canonicalize_expr(value, signatures, warnings)?;
                }
            }
        }
        Stmt::Definition {
            name,
            type_ref,
            value,
            span,
            reaction,
            ..
        } => {
            canonicalize_ident(name, *span, warnings)?;
            canonicalize_type_ref(type_ref, *span, warnings, signatures)?;
            if let Some(registration)=reaction {
                canonicalize_ident(&mut registration.alert_type,*span,warnings)?;
                canonicalize_ident(&mut registration.payload.pin_name,registration.payload.span,warnings)?;
                canonicalize_type_ref(&mut registration.payload.type_ref,registration.payload.span,warnings,signatures)?;
            }
            canonicalize_expr(value, signatures, warnings)?;
        }
        Stmt::DerivedBinding {name,value,span,..} => {
            canonicalize_ident(name,*span,warnings)?;
            canonicalize_expr(value,signatures,warnings)?;
        }
        Stmt::Mutate { target, value, .. } => {
            canonicalize_expr(target, signatures, warnings)?;
            canonicalize_expr(value, signatures, warnings)?;
        }
        Stmt::ResultFlow {
            producer,
            destination,
            ..
        } => {
            canonicalize_expr(producer, signatures, warnings)?;
            canonicalize_expr(destination, signatures, warnings)?;
        }
        Stmt::Expr { expr, .. } => {
            canonicalize_expr(expr, signatures, warnings)?;
            if let ExprKind::Infix { left, op, right } = &expr.kind {
                if op == "<" && (matches!(left.kind, ExprKind::Var(_) | ExprKind::MultiAxisSelection(_) | ExprKind::FieldAccess { .. })
                    || matches!(&left.kind, ExprKind::Call { func, .. } if func == "차림.값")) {
                    warnings.push(LintWarning {
                        code: W_SPLIT_ARROW,
                        span: left.span.merge(&right.span),
                        message: "`<`와 `-`를 띄어 써서 크기를 견주는 식으로 읽었고, 그 결과는 쓰이지 않습니다. 값을 담으려면 `<-`를 붙여 쓰세요".into(),
                    });
                }
            }
        }
        Stmt::Receive {
            condition, body, ..
        } => {
            if let Some(condition) = condition {
                canonicalize_expr(condition, signatures, warnings)?;
            }
            canonicalize_body(body, signatures, warnings)?;
        }
        Stmt::Send {
            sender,
            payload,
            receiver,
            ..
        } => {
            if let Some(sender) = sender {
                canonicalize_expr(sender, signatures, warnings)?;
            }
            canonicalize_expr(payload, signatures, warnings)?;
            canonicalize_expr(receiver, signatures, warnings)?;
        }
        Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
            canonicalize_expr(expr, signatures, warnings)?
        }
        Stmt::PublicObservation { fields, .. } => {
            for field in fields {
                canonicalize_expr(&mut field.value, signatures, warnings)?;
            }
        }
        Stmt::MetaBlock { .. } => {}
        Stmt::Pragma { .. } => {}
        Stmt::Return { value, .. } => canonicalize_expr(value, signatures, warnings)?,
        Stmt::If {
            condition,
            then_body,
            else_body,
            else_is_chain,
            ..
        } => {
            if *else_is_chain {
                lint_open_condition_chain(else_body.as_ref(), warnings);
            }
            canonicalize_expr(condition, signatures, warnings)?;
            canonicalize_body(then_body, signatures, warnings)?;
            if let Some(body) = else_body {
                canonicalize_body(body, signatures, warnings)?;
            }
        }
        Stmt::Try { action, body, .. } => {
            canonicalize_expr(action, signatures, warnings)?;
            canonicalize_body(body, signatures, warnings)?;
        }
        Stmt::Choose {
            branches,
            else_body,
            ..
        } => {
            for branch in branches {
                canonicalize_expr(&mut branch.condition, signatures, warnings)?;
                canonicalize_body(&mut branch.body, signatures, warnings)?;
            }
            canonicalize_body(else_body, signatures, warnings)?;
        }
        Stmt::Repeat { body, .. } => {
            canonicalize_body(body, signatures, warnings)?;
        }
        Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => {
            canonicalize_body(body, signatures, warnings)?;
        }
        Stmt::Hook { body, .. } => {
            canonicalize_body(body, signatures, warnings)?;
        }
        Stmt::HookWhenBecomes {
            condition, body, ..
        }
        | Stmt::HookWhile {
            condition, body, ..
        } => {
            canonicalize_expr(condition, signatures, warnings)?;
            canonicalize_body(body, signatures, warnings)?;
        }
        Stmt::While {
            condition, body, ..
        } => {
            canonicalize_expr(condition, signatures, warnings)?;
            canonicalize_body(body, signatures, warnings)?;
        }
        Stmt::ForEach {
            item,
            item_type,
            iterable,
            body,
            span,
            ..
        } => {
            canonicalize_ident(item, *span, warnings)?;
            if let Some(type_ref) = item_type.as_mut() {
                canonicalize_type_ref(type_ref, *span, warnings, signatures)?;
            }
            canonicalize_expr(iterable, signatures, warnings)?;
            canonicalize_body(body, signatures, warnings)?;
        }
        Stmt::Quantifier {
            variable,
            domain,
            body,
            span,
            ..
        } => {
            canonicalize_ident(variable, *span, warnings)?;
            canonicalize_type_ref(domain, *span, warnings, signatures)?;
            canonicalize_body(body, signatures, warnings)?;
            // A law is stated, never judged: the run passes it by. Say so where it stands.
            warnings.push(LintWarning {
                code: W_LAW_STATED_ONLY,
                span: *span,
                message: "이 법칙은 적기만 했습니다. 맞는지 살피지 않았습니다.".to_string(),
            });
        }
        Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
        Stmt::Contract {
            condition,
            then_body,
            else_body,
            ..
        } => {
            canonicalize_expr(condition, signatures, warnings)?;
            if let Some(body) = then_body {
                canonicalize_body(body, signatures, warnings)?;
            }
            canonicalize_body(else_body, signatures, warnings)?;
        }
        Stmt::Guard {
            condition, body, ..
        } => {
            canonicalize_expr(condition, signatures, warnings)?;
            canonicalize_body(body, signatures, warnings)?;
        }
    }
    Ok(())
}

fn canonicalize_expr(
    expr: &mut Expr,
    signatures: &CanonicalSeedContext,
    warnings: &mut Vec<LintWarning>,
) -> Result<(), ParseError> {
    match &mut expr.kind {
        ExprKind::MathematicalSet(_) => {},
        ExprKind::SumBranchValue { owner, applied_owner, branch, payload } => {
            if let Some(kind)=applied_owner {
                canonicalize_type_ref(kind,expr.span,warnings,signatures)?;
                *owner=crate::sum_owner::resolve_applied_sum_owner(kind,expr.span)
                    .map_err(|message|ParseError{span:expr.span,message})?.key;
            }
            else {canonicalize_ident(owner, expr.span, warnings)?;}
            canonicalize_ident(branch, expr.span, warnings)?;
            for payload in payload {
                canonicalize_ident(&mut payload.pin,payload.span,warnings)?;
                canonicalize_expr(&mut payload.value, signatures, warnings)?;
            }
        }
        ExprKind::Tensor(value) => {
            if let TensorProviderExpr::FromCollection{element_type,..}=value {
                canonicalize_type_ref(element_type,expr.span,warnings,signatures)?;
            }
            canonicalize_expr(value.input_mut(), signatures, warnings)?;
        },
        ExprKind::MultiAxisSelection(value) => {
            for child in value.children_mut() { canonicalize_expr(child, signatures, warnings)?; }
        }
        ExprKind::Var(name) => canonicalize_ident(name, expr.span, warnings)?,
        ExprKind::FieldAccess { target, field, .. } => {
            canonicalize_expr(target, signatures, warnings)?;
            canonicalize_ident(field, expr.span, warnings)?;
        }
        ExprKind::Call { args, func } => {
            canonicalize_ident(func, expr.span, warnings)?;
            for arg in args {
                canonicalize_expr(&mut arg.expr, signatures, warnings)?;
                if let Some(pin) = &mut arg.resolved_pin {
                    canonicalize_ident(pin, arg.span, warnings)?;
                }
                canonicalize_call_arg_josa(arg, func, signatures);
                lint_call_arg_josa_conflict(arg, func, signatures, warnings);
            }
        }
        ExprKind::ProductConstruction { owner, fields, .. } => {
            canonicalize_ident(owner, expr.span, warnings)?;
            for field in fields {
                if let Some(name) = &mut field.resolved_pin {
                    canonicalize_ident(name, field.span, warnings)?;
                }
                canonicalize_expr(&mut field.expr, signatures, warnings)?;
            }
        }
        ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => {
            for element in elements {
                canonicalize_expr(element, signatures, warnings)?;
            }
        }
        ExprKind::SelectionPlace { target, index } => {
            canonicalize_expr(target, signatures, warnings)?;
            canonicalize_expr(index, signatures, warnings)?;
        }
        ExprKind::Choice { condition, then_value, else_value } => { canonicalize_expr(condition, signatures, warnings)?; canonicalize_expr(then_value, signatures, warnings)?; canonicalize_expr(else_value, signatures, warnings)?; }
        ExprKind::Infix { left, right, .. } => {
            canonicalize_expr(left, signatures, warnings)?;
            canonicalize_expr(right, signatures, warnings)?;
        }
        ExprKind::Suffix { value, .. } => canonicalize_expr(value, signatures, warnings)?,
        ExprKind::FunctionBlock{statements,result}=>{
            canonicalize_body(statements,signatures,warnings)?;canonicalize_expr(result,signatures,warnings)?;
        }
        ExprKind::Thunk(body) => canonicalize_body(body, signatures, warnings)?,
        ExprKind::Eval { thunk, .. } => canonicalize_expr(thunk, signatures, warnings)?,
        ExprKind::SeedLiteral { param, body } => {
            for part in param.split(',') {
                let candidate = part.trim();
                if !candidate.is_empty() {
                    let mut name = candidate.to_string();
                    canonicalize_ident(&mut name, expr.span, warnings)?;
                }
            }
            canonicalize_expr(body, signatures, warnings)?;
        }
        ExprKind::Pipe { stages } => {
            for stage in stages {
                canonicalize_expr(stage, signatures, warnings)?;
            }
        }
        ExprKind::Pack { fields } => {
            for (name, value) in fields {
                canonicalize_ident(name, expr.span, warnings)?;
                canonicalize_expr(value, signatures, warnings)?;
            }
        }
        ExprKind::Assertion(_) => {}
        ExprKind::Formula(_) => {}
        ExprKind::Template(_) => {}
        ExprKind::StateMachineSpec(_) | ExprKind::StateMachine(_) => {}
        ExprKind::TemplateRender { inject, .. } => {
            for (_, value) in inject {
                canonicalize_expr(value, signatures, warnings)?;
            }
        }
        ExprKind::FormulaEval { inject, .. } => {
            for (_, value) in inject {
                canonicalize_expr(value, signatures, warnings)?;
            }
        }
        ExprKind::Nuance { expr, .. } => canonicalize_expr(expr, signatures, warnings)?,
        ExprKind::Literal(_) | ExprKind::FlowValue => {}
    }
    Ok(())
}

fn canonicalize_call_arg_josa(
    arg: &mut ArgBinding,
    func: &str,
    signatures: &CanonicalSeedContext,
) {
    let Some(josa) = arg.josa.as_ref() else {
        return;
    };
    let Some(pin) = arg.resolved_pin.as_deref() else {
        return;
    };
    let Some(params) = signatures.get(func) else {
        return;
    };
    let Some(param) = params.iter().find(|param| param.pin_name == pin) else {
        return;
    };
    if !param.josa_list.iter().any(|candidate| candidate == josa) {
        return;
    }
    if let Some(primary_josa) = param.josa_list.first() {
        arg.josa = Some(primary_josa.clone());
    }
}

fn lint_call_arg_josa_conflict(
    arg: &ArgBinding,
    func: &str,
    signatures: &CanonicalSeedContext,
    warnings: &mut Vec<LintWarning>,
) {
    if !matches!(arg.binding_reason, BindingReason::UserFixed) {
        return;
    }
    let Some(josa) = arg.josa.as_deref() else {
        return;
    };
    let Some(pin) = arg.resolved_pin.as_deref() else {
        return;
    };
    let Some(params) = signatures.get(func) else {
        return;
    };
    let matches: Vec<&ParamPin> = params
        .iter()
        .filter(|param| param.josa_list.iter().any(|candidate| candidate == josa))
        .collect();
    if matches.len() < 2 {
        return;
    }
    if !matches.iter().any(|param| param.pin_name == pin) {
        return;
    }
    warnings.push(LintWarning {
        code: "W_CALL_JOSA_CONFLICT_FIXED",
        span: arg.span,
        message: format!(
            "호출 `{func}`에서 조사 `{josa}`는 여러 핀에 걸칩니다. 현재 인자는 `값:핀` 고정으로 해석했습니다"
        ),
    });
}

fn canonicalize_type_ref(
    type_ref: &mut TypeRef,
    span: Span,
    warnings: &mut Vec<LintWarning>,
    context:&CanonicalSeedContext,
) -> Result<(), ParseError> {
    match type_ref {
        TypeRef::CardCallEquality {left,right} => {
            for call in [left,right] {
                canonicalize_ident(&mut call.name, call.span, warnings)?;
                canonicalize_ident(&mut call.pin, call.pin_span, warnings)?;
                canonicalize_ident(&mut call.argument, call.argument_span, warnings)?;
            }
        }
        TypeRef::AlgebraNonzero {term} => { canonicalize_algebra_term(term,warnings)?; }
        TypeRef::AlgebraEquality {left,right} => {
            canonicalize_algebra_term(left,warnings)?;
            canonicalize_algebra_term(right,warnings)?;
        }
        TypeRef::StructureLaw { structure, member } => {
            canonicalize_ident(structure, span, warnings)?;
            canonicalize_ident(member, span, warnings)?;
        }
        TypeRef::Tuple(items) | TypeRef::PropositionConjunction(items) => {
            for item in items {
                canonicalize_type_ref(item, span, warnings, context)?;
            }
        }
        TypeRef::Tensor { element, .. } => canonicalize_type_ref(element, span, warnings, context)?,
        TypeRef::Named(name) => {
            canonicalize_ident(name, span, warnings)?;
            // M-A: only the builtin declaration alias. A schema owner in the
            // actual lexical type scope takes precedence; value identifiers,
            // function names and applied constructor names are not rewritten.
            *name=resolve_declared_type_spelling(name,context.su_alias,&context.declared_types,false);
        }
        TypeRef::Applied { name, args } => {
            canonicalize_ident(name, span, warnings)?;
            *name=resolve_declared_type_spelling(name,context.su_alias,&context.declared_types,true);
            for arg in args {
                canonicalize_type_ref(arg, span, warnings, context)?;
            }
        }
        TypeRef::Function { params, result } => {
            for param in params {
                canonicalize_type_ref(param, span, warnings, context)?;
            }
            canonicalize_type_ref(result, span, warnings, context)?;
        }
        TypeRef::Infer => {}
    }
    Ok(())
}

/// Common declaration-side alias resolution, not a TypeIdentity issuer.
/// Registration's static owner uses the same lexical shadow rule; it must
/// still resolve the resulting name to its actual declaration/builtin owner.
pub fn resolve_declared_type_spelling(name:&str,su_alias:bool,declared_types:&HashSet<String>,applied:bool)->String {
    if !applied&&su_alias&&name=="수"&&!declared_types.contains(name) {return "셈수".into();}
    if declared_types.contains(name) && crate::stdlib::is_retired_integer_spelling(name) { return name.to_owned(); }
    canonical_type_alias(name).unwrap_or(name).to_owned()
}

fn canonical_type_alias(name: &str) -> Option<&'static str> {
    match name.trim() {
        "셈수" | "셈수2" | "셈수4" | "셈수8" | "fixed64" | "sim_num" => Some("셈수"),
        "바른수" | "바른수1" | "바른수2" | "바른수4" | "바른수8" | "정수" | "int" | "int64" => {
            Some("바른수")
        }
        "큰바른수" | "bigint" | "big_int" => Some("큰바른수"),
        "나눔수" | "유리수" | "rational" | "ratio" | "frac" => Some("나눔수"),
        "곱수" | "factor" | "factorized" | "primepow" => Some("곱수"),
        "논" | "bool" | "boolean" => Some("참거짓"),
        "목록" | "list" => Some("차림"),
        "모둠" | "set" => Some("모음"),
        "그림표" | "map" => Some("짝맞춤"),
        "값꾸러미" | "pack" => Some("묶음"),
        _ => None,
    }
}

fn canonicalize_ident(
    name: &mut String,
    span: Span,
    warnings: &mut Vec<LintWarning>,
) -> Result<(), ParseError> {
    if let Some(entry) = term_map::find_legacy_term(name.as_str()) {
        warnings.push(LintWarning {
            code: entry.code,
            span,
            message: format!(
                "TERM-LINT-01: 레거시 용어 '{}'{particle_2} '{}'{particle} 권장합니다",
                entry.input, entry.canonical,
                particle_2 = crate::name_particle(&entry.input, "는"),
                particle = crate::name_particle(&entry.canonical, "를")
            ),
        });
    }
    Ok(())
}

fn collect_known_seeds(program: &CanonProgram) -> HashSet<String> {
    let mut known = HashSet::new();
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        if seed.seed_kind.is_schema() { continue; }
        known.extend(seed.callable_surface_names());
    }
    for sig in minimal_stdlib_sigs() {
        known.insert(sig.name.to_string());
    }
    known
}

fn collect_seed_signatures(program: &CanonProgram) -> CanonicalSeedContext {
    let mut signatures = HashMap::new();
    let mut declared_types=HashSet::new();
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        if seed.seed_kind.is_schema() {declared_types.insert(seed.canonical_name.clone());continue;}
        for surface in seed.callable_surface_names() {
            signatures.insert(surface, seed.params.clone());
        }
    }
    for statement in &program.root_stmts {
        if let Stmt::SumDefinition{name,..}=statement {declared_types.insert(name.clone());}
    }
    CanonicalSeedContext {signatures,declared_types,su_alias:program.source_epoch==SourceEpoch::V25,registered_sum_pins:program.origin.registered_sum_pin_order.clone()}
}

fn collect_stdlib_names() -> HashSet<String> {
    let mut names = HashSet::new();
    for sig in minimal_stdlib_sigs() {
        names.insert(sig.name.to_string());
    }
    names
}

struct TaillessLintContext<'a> {
    known_seeds: &'a HashSet<String>,
    stdlib_names: &'a HashSet<String>,
    registered_calls: HashSet<NodeId>,
    canonical_receiver_calls: HashSet<NodeId>,
    origin: &'a OriginMap,
}

fn lint_tailless_calls(
    program: &CanonProgram,
    known_seeds: &HashSet<String>,
    stdlib_names: &HashSet<String>,
    warnings: &mut Vec<LintWarning>,
) {
    let registered_names: HashSet<_> = program.origin.registered_public_sites()
        .iter().filter(|site| site.pin().is_none())
        .map(|site| (site.span().start, site.span().end))
        .collect();
    let registered_calls = program.origin.authored_call_name_spans.iter()
        .filter(|(_, span)| registered_names.contains(&(span.start, span.end)))
        .map(|(&id, _)| id)
        .collect();
    // The V25 parser retains exact authored name candidates and pin/particle
    // sites. A canonical call with a supplied receiver is already admitted;
    // the generic predecessor suffix lint must not contradict that admission.
    let mut canonical_receiver_calls = HashSet::new();
    if program.source_epoch == SourceEpoch::V25 {
        let direct_seeds: HashMap<_, _> = program.items.iter().filter_map(|item| {
            let TopLevelItem::SeedDef(seed) = item;
            (seed.seed_kind == SeedKind::Semssi && !seed.params.is_empty()
                && seed.alternate_forms.is_empty()).then_some((seed.id, seed.canonical_name.as_str()))
        }).collect();
        for (&call, candidates) in &program.origin.authored_call_candidates {
            let Some(name) = program.origin.authored_call_name_spans.get(&call)
                .and_then(|span| program.origin.source.get(span.start..span.end)) else { continue };
            if !candidates.is_empty() && candidates.iter().all(|id| direct_seeds.get(id) == Some(&name)) {
                canonical_receiver_calls.insert(call);
            }
        }
    }
    let context = TaillessLintContext { known_seeds, stdlib_names, registered_calls,
        canonical_receiver_calls, origin: &program.origin };
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        if let Some(body) = &seed.body {
            lint_tailless_body(body, &context, warnings);
        }
    }
}

fn lint_tailless_body(
    body: &Body,
    context: &TaillessLintContext<'_>,
    warnings: &mut Vec<LintWarning>,
) {
    for stmt in &body.stmts {
        match stmt {
            Stmt::SumDefinition { .. } => {}
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                lint_tailless_expr(subject, context, warnings);
                for arm in arms {
                    lint_tailless_body(&arm.body, context, warnings);
                }
                if let Some(body) = default_body {
                    lint_tailless_body(body, context, warnings);
                }
            }
            Stmt::DeclBlock { items, .. } => {
                for item in items {
                    if let Some(value) = &item.value {
                        lint_tailless_expr(value, context, warnings);
                    }
                }
            }
            Stmt::Expr { expr, .. } => {
                if let ExprKind::Var(name) = &expr.kind {
                    if context.known_seeds.contains(name) && !context.stdlib_names.contains(name) {
                        warnings.push(LintWarning {
                            code: "E_CALL_TAIL_MISSING_STMT",
                            span: expr.span,
                            message: format!(
                                "호출 꼬리가 필요합니다. 예: '{}하기.' 또는 '{}기.'",
                                name, name
                            ),
                        });
                    }
                }
                lint_tailless_expr(expr, context, warnings);
            }
            Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
                lint_tailless_expr(expr, context, warnings);
            }
            Stmt::ResultFlow {
                producer,
                destination,
                ..
            } => {
                lint_tailless_expr(producer, context, warnings);
                lint_tailless_expr(destination, context, warnings);
            }
            Stmt::Receive {
                condition, body, ..
            } => {
                if let Some(condition) = condition {
                    lint_tailless_expr(condition, context, warnings);
                }
                lint_tailless_body(body, context, warnings);
            }
            Stmt::Send {
                sender,
                payload,
                receiver,
                ..
            } => {
                if let Some(sender) = sender {
                    lint_tailless_expr(sender, context, warnings);
                }
                lint_tailless_expr(payload, context, warnings);
                lint_tailless_expr(receiver, context, warnings);
            }
            Stmt::PublicObservation { fields, .. } => {
                for field in fields {
                    lint_tailless_expr(&field.value, context, warnings);
                }
            }
            Stmt::MetaBlock { .. } => {}
            Stmt::Pragma { .. } => {}
            Stmt::Definition { value, .. } | Stmt::DerivedBinding {value,..} => {
                lint_tailless_expr(value, context, warnings);
            }
            Stmt::Mutate { target, value, .. } => {
                lint_tailless_expr(target, context, warnings);
                lint_tailless_expr(value, context, warnings);
            }
            Stmt::Return { value, .. } => {
                lint_tailless_expr(value, context, warnings);
            }
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                lint_tailless_expr(condition, context, warnings);
                lint_tailless_body(then_body, context, warnings);
                if let Some(body) = else_body {
                    lint_tailless_body(body, context, warnings);
                }
            }
            Stmt::Try { action, body, .. } => {
                lint_tailless_expr(action, context, warnings);
                lint_tailless_body(body, context, warnings);
            }
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => {
                for branch in branches {
                    lint_tailless_expr(&branch.condition, context, warnings);
                    lint_tailless_body(&branch.body, context, warnings);
                }
                lint_tailless_body(else_body, context, warnings);
            }
            Stmt::Repeat { body, .. } => {
                lint_tailless_body(body, context, warnings)
            }
            Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => {
                lint_tailless_body(body, context, warnings)
            }
            Stmt::Hook { body, .. } => {
                lint_tailless_body(body, context, warnings)
            }
            Stmt::HookWhenBecomes {
                condition, body, ..
            }
            | Stmt::HookWhile {
                condition, body, ..
            } => {
                lint_tailless_expr(condition, context, warnings);
                lint_tailless_body(body, context, warnings);
            }
            Stmt::While {
                condition, body, ..
            } => {
                lint_tailless_expr(condition, context, warnings);
                lint_tailless_body(body, context, warnings);
            }
            Stmt::ForEach { iterable, body, .. } => {
                lint_tailless_expr(iterable, context, warnings);
                lint_tailless_body(body, context, warnings);
            }
            Stmt::Quantifier { body, .. } => {
                lint_tailless_body(body, context, warnings);
            }
            Stmt::Contract {
                condition,
                then_body,
                else_body,
                ..
            } => {
                lint_tailless_expr(condition, context, warnings);
                if let Some(body) = then_body {
                    lint_tailless_body(body, context, warnings);
                }
                lint_tailless_body(else_body, context, warnings);
            }
            Stmt::Guard {
                condition, body, ..
            } => {
                lint_tailless_expr(condition, context, warnings);
                lint_tailless_body(body, context, warnings);
            }
            Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
        }
    }
}

fn lint_tailless_expr(
    expr: &Expr,
    context: &TaillessLintContext<'_>,
    warnings: &mut Vec<LintWarning>,
) {
    match &expr.kind {
        ExprKind::MathematicalSet(_) => {},
        ExprKind::SumBranchValue { payload, .. } => {
            for payload in payload {
                lint_tailless_expr(&payload.value, context, warnings);
            }
        }
        ExprKind::ProductConstruction { fields, .. } => {
            for field in fields {
                lint_tailless_expr(&field.expr, context, warnings);
            }
        }
        ExprKind::Tensor(value) => lint_tailless_expr(value.input(), context, warnings),
        ExprKind::MultiAxisSelection(value) => {
            for child in value.children() { lint_tailless_expr(child, context, warnings); }
        }
        ExprKind::Call { args, func } => {
            if context.known_seeds.contains(func)
                && !context.stdlib_names.contains(func)
                && !has_call_tail(func)
                && !context.registered_calls.contains(&expr.id)
                && !(context.canonical_receiver_calls.contains(&expr.id)
                    && args.iter().any(|arg| context.origin.authored_pin_label_spans.contains_key(&arg.id)
                        || context.origin.authored_particle_spans.contains_key(&arg.id)
                        || (arg.binding_reason == BindingReason::UserFixed
                            && context.origin.authored_argument_order.get(&expr.id)
                                .is_some_and(|authored| authored.contains(&arg.id)))))
            {
                warnings.push(LintWarning {
                    code: "E_CALL_TAIL_MISSING_AFTER_ARGS",
                    span: expr.span,
                    message: format!(
                        "호출 꼬리가 필요합니다. 예: '{}하기.' 또는 '{}기.'",
                        func, func
                    ),
                });
            }
            for arg in args {
                lint_tailless_expr(&arg.expr, context, warnings);
            }
        }
        ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => {
            for element in elements {
                lint_tailless_expr(element, context, warnings);
            }
        }
        ExprKind::SelectionPlace { target, index } => {
            lint_tailless_expr(target, context, warnings);
            lint_tailless_expr(index, context, warnings);
        }
        ExprKind::FieldAccess { target, .. } => {
            lint_tailless_expr(target, context, warnings)
        }
        ExprKind::Choice { condition, then_value, else_value } => { lint_tailless_expr(condition, context, warnings); lint_tailless_expr(then_value, context, warnings); lint_tailless_expr(else_value, context, warnings); }
        ExprKind::Infix { left, right, .. } => {
            lint_tailless_expr(left, context, warnings);
            lint_tailless_expr(right, context, warnings);
        }
        ExprKind::Suffix { value, .. } => {
            lint_tailless_expr(value, context, warnings)
        }
        ExprKind::FunctionBlock{statements,result}=>{
            lint_tailless_body(statements, context, warnings);
            lint_tailless_expr(result, context, warnings);
        }
        ExprKind::Thunk(body) => lint_tailless_body(body, context, warnings),
        ExprKind::Eval { thunk, .. } => {
            lint_tailless_expr(thunk, context, warnings)
        }
        ExprKind::SeedLiteral { body, .. } => {
            lint_tailless_expr(body, context, warnings)
        }
        ExprKind::Pipe { stages } => {
            for stage in stages {
                lint_tailless_expr(stage, context, warnings);
            }
        }
        ExprKind::Pack { fields } => {
            for (_, value) in fields {
                lint_tailless_expr(value, context, warnings);
            }
        }
        ExprKind::TemplateRender { inject, .. } => {
            for (_, value) in inject {
                lint_tailless_expr(value, context, warnings);
            }
        }
        ExprKind::FormulaEval { inject, .. } => {
            for (_, value) in inject {
                lint_tailless_expr(value, context, warnings);
            }
        }
        ExprKind::Nuance { expr, .. } => {
            lint_tailless_expr(expr, context, warnings)
        }
        ExprKind::Literal(_)
        | ExprKind::Var(_)
        | ExprKind::FlowValue
        | ExprKind::Assertion(_)
        | ExprKind::Formula(_)
        | ExprKind::Template(_)
        | ExprKind::StateMachineSpec(_) | ExprKind::StateMachine(_) => {}
    }
}

fn authored_call_has_tail(source: &str, span: Span) -> bool {
    source
        .get(span.start..span.end)
        .is_some_and(|text| has_call_tail(text.trim_end()))
}

fn has_call_tail(name: &str) -> bool {
    let tails = ["기", "하기", "고", "하고", "면", "하면"];
    tails.iter().any(|tail| name.ends_with(tail))
}

#[cfg(test)]
mod canonical_receiver_lint_tests {
    use super::*;

    #[test]
    fn admitted_canonical_receivers_do_not_require_a_generated_tail() {
        let head = "(값:바른수~을) 두배:바른수:셈씨 := { (값 * 2) -> 두배. }.";
        for (call, expects_warning) in [
            ("(값=3) 두배", false),
            ("3:값 두배", false),
            ("3~을 두배", false),
            ("(값=3) 두배하기", false),
            ("(3) 두배", true),
        ] {
            let source = format!("{head} (물:바른수) 바깥:바른수:셈씨 := {{ ({call}) -> 바깥. }}. ((물=1) 바깥) 보여주기.");
            let mut program = crate::parse_v25(&source, "receiver.ddn").expect(call);
            let report = canonicalize(&mut program).expect(call);
            assert_eq!(report.warnings.iter().any(|warning| warning.code == "E_CALL_TAIL_MISSING_AFTER_ARGS"), expects_warning, "{call}: {:?}", report.warnings.iter().map(|warning| warning.code).collect::<Vec<_>>());
        }
    }
}

#[cfg(test)]
mod declared_su_alias_tests {
    use super::*;

    #[test]
    fn declared_su_alias_is_scoped_to_type_children() {
        let source="(값:수) 값전달:수:셈씨 := { 값전달 <- 값. }. 자료:(수)차림 := 차림[1,2]. 수 := \"그대로\".";
        let mut program=crate::parse_v25(source,"declared-su.ddn").unwrap();
        canonicalize(&mut program).unwrap();
        let TopLevelItem::SeedDef(seed)=&program.items[0];
        assert_eq!(seed.params[0].type_ref,TypeRef::Named("셈수".into()));
        assert_eq!(seed.result_type,Some(TypeRef::Named("셈수".into())));
        let output=crate::Normalizer::normalize_reparseable_source(&program,crate::NormalizationLevel::N1);
        assert!(output.contains("(수) 차림"),"{output}");
        let mut reparsed=crate::parse_v25(&output,"declared-su.ddn").unwrap();
        canonicalize(&mut reparsed).unwrap();
        let roundtrip=crate::Normalizer::normalize_reparseable_source(&reparsed,crate::NormalizationLevel::N1);
        assert_eq!(output, roundtrip);
        assert!(crate::normalize(&program,crate::NormalizationLevel::N1).contains("(셈수) 차림"));
        assert!(output.contains("수 :="),"value identifier must remain: {output}");
        assert!(output.contains("\"그대로\""));
    }

    #[test]
    fn declared_su_alias_preserves_actual_user_type_owner() {
        let source="(내용:글) 수:묶음씨 := {}. (값:수) 그대로:수:셈씨 := { 그대로 <- 값. }.";
        let mut program=crate::parse_v25(source,"user-su.ddn").unwrap();
        canonicalize(&mut program).unwrap();
        let seed=program.items.iter().find_map(|item|match item {TopLevelItem::SeedDef(seed) if seed.canonical_name=="그대로"=>Some(seed),_=>None}).unwrap();
        assert_eq!(seed.params[0].type_ref,TypeRef::Named("수".into()));
        assert_eq!(seed.result_type,Some(TypeRef::Named("수".into())));
    }

    #[test]
    fn declared_su_alias_does_not_rewrite_legacy_or_constructor_names() {
        let mut context=CanonicalSeedContext {signatures:HashMap::new(),declared_types:HashSet::new(),su_alias:false,registered_sum_pins:None};
        let mut kind=TypeRef::Named("수".into());
        let span=Span{start:0,end:0};
        canonicalize_type_ref(&mut kind,span,&mut vec![],&context).unwrap();
        assert_eq!(kind,TypeRef::Named("수".into()));
        context.su_alias=true;
        let mut applied=TypeRef::Applied{name:"수".into(),args:vec![TypeRef::Named("수".into())]};
        canonicalize_type_ref(&mut applied,span,&mut vec![],&context).unwrap();
        assert_eq!(applied,TypeRef::Applied{name:"수".into(),args:vec![TypeRef::Named("셈수".into())]});
    }
}

fn canonicalize_algebra_term(term:&mut crate::ast::AlgebraTermSyntax,warnings:&mut Vec<LintWarning>) -> Result<(),ParseError> {
    use crate::ast::AlgebraTermKind;
    match &mut term.kind {
        AlgebraTermKind::Name(name)=>canonicalize_ident(name,term.span,warnings)?,
        AlgebraTermKind::Integer(_)=>{},
        AlgebraTermKind::Add(a,b)|AlgebraTermKind::Subtract(a,b)|AlgebraTermKind::Multiply(a,b)|AlgebraTermKind::RationalDivide(a,b)=>{
            canonicalize_algebra_term(a,warnings)?;canonicalize_algebra_term(b,warnings)?;
        }
        AlgebraTermKind::DivideByInteger(a,_)=>canonicalize_algebra_term(a,warnings)?,
    }
    Ok(())
}


/// Resolve only J1 type-role spellings inside actual typed AST slots.
/// This does not create a type identity/proof or modify authored source text.
pub(crate) fn resolve_j1_type_roles(program:&mut CanonProgram)->Result<(),ParseError>{
    let declared=program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)|seed.seed_kind.is_schema().then_some(seed.canonical_name.clone())).collect::<std::collections::HashSet<_>>();
    fn types(root:&mut TypeRef,declared:&std::collections::HashSet<String>)->Result<(),ParseError>{
        let mut pending=vec![root];
        while let Some(ty)=pending.pop(){match ty{
            TypeRef::Named(name) if matches!(name.as_str(),"有理数"|"真偽"|"整数")=>{
                if declared.contains(name){return Err(ParseError{span:Span::new(0,0),message:"E_J1_TYPE_ROLE_AMBIGUOUS: 선언 형식과 기본 타입 역할이 충돌합니다".into()});}
                *name=match name.as_str(){"有理数"=>"나눔수","整数"=>"바른수",_=>"참거짓"}.into();
            },
            TypeRef::Applied{args,..}|TypeRef::Tuple(args)|TypeRef::PropositionConjunction(args)=>pending.extend(args.iter_mut()),
            TypeRef::Tensor{element,..}=>pending.push(element),
            TypeRef::Function{params,result}=>{pending.extend(params.iter_mut());pending.push(result);},
            _=>{},
        }}Ok(())
    }
    for TopLevelItem::SeedDef(seed) in &mut program.items{
        for pin in &mut seed.params{types(&mut pin.type_ref,&declared)?;}
        if let Some(result)=&mut seed.result_type{types(result,&declared)?;}
        if let Some(body)=&mut seed.body{for stmt in &mut body.stmts{if let Stmt::Definition{type_ref,..}=stmt{types(type_ref,&declared)?;}}}
    }
    for stmt in &mut program.root_stmts{if let Stmt::Definition{type_ref,..}=stmt{types(type_ref,&declared)?;}}
    Ok(())
}
