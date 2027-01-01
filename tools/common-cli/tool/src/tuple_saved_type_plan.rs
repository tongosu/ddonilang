//! Private compilation-local Tuple persistence evidence. No stored NodeId,
//! ambient registry lookup, runtime value-shape inference or JSON import.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use ddonirang_core::platform::RecordFieldType;
use ddonirang_lang::{CanonProgram, Expr, ExprKind, Literal, NodeId, Stmt, TensorAxisSelector, TypeRef};
use ddonirang_lang::runtime::{record_type_identity, RecordSchemas};

pub(crate) fn resolve_nominal_type(kind:&RecordFieldType,nominals:&BTreeMap<String,(u8,[u8;32])>)->RecordFieldType {
    enum Job<'a>{Type(&'a RecordFieldType),Tuple(usize),Applied(&'a str,usize),Record(Vec<String>)}
    let mut jobs=vec![Job::Type(kind)];let mut built=Vec::new();
    while let Some(job)=jobs.pop(){match job {
        Job::Type(RecordFieldType::Named{name})=>built.push(if let Some((category,id))=nominals.get(name){
            RecordFieldType::ResolvedNominalV1{category:*category,name_type_identity:*id}
        }else{RecordFieldType::Named{name:name.clone()}}),
        Job::Type(RecordFieldType::ResolvedNominalV1{category,name_type_identity})=>built.push(RecordFieldType::ResolvedNominalV1{category:*category,name_type_identity:*name_type_identity}),
        Job::Type(RecordFieldType::RegisteredAtomV1)=>built.push(RecordFieldType::RegisteredAtomV1),
        Job::Type(RecordFieldType::Tuple{items})=>{jobs.push(Job::Tuple(items.len()));jobs.extend(items.iter().rev().map(Job::Type));},
        Job::Type(RecordFieldType::Applied{name,args})=>{jobs.push(Job::Applied(name,args.len()));jobs.extend(args.iter().rev().map(Job::Type));},
        Job::Type(RecordFieldType::Record{fields})=>{jobs.push(Job::Record(fields.keys().cloned().collect()));jobs.extend(fields.values().rev().map(Job::Type));},
        Job::Tuple(n)=>{let items=built.split_off(built.len()-n);built.push(RecordFieldType::Tuple{items});},
        Job::Applied(name,n)=>{let args=built.split_off(built.len()-n);built.push(RecordFieldType::Applied{name:name.into(),args});},
        Job::Record(keys)=>{let values=built.split_off(built.len()-keys.len());built.push(RecordFieldType::Record{fields:keys.into_iter().zip(values).collect()});},
    }}
    built.pop().expect("complete declaration type")
}

#[derive(Clone, Debug)]
struct Binding { root: NodeId, kind: Option<RecordFieldType>, equation: bool }

#[derive(Clone, Default, Debug)]
pub(crate) struct TupleSavedTypePlan {
    rows: BTreeMap<String, Binding>,
    writes: BTreeMap<NodeId, (String, NodeId)>,
    rejected: BTreeSet<String>,
    integer_producers: BTreeMap<String, RecordFieldType>,
    runtime_rejected: BTreeSet<String>,
    // Slots first written inside a block. Sibling blocks reuse one descriptor.
    block_roots: BTreeMap<String, Binding>,
    // Names also written at the top level. Such a write may come after a block.
    root_writes: BTreeSet<String>,
    read_numbers: BTreeMap<String, (NodeId, ReadNumbers)>,
    sequence: BTreeMap<String, (Vec<ReadSlot>, Option<ReadSlot>)>,
    read_replacements: BTreeMap<NodeId, String>,
    scalar_display: BTreeMap<String, (NodeId, ddonirang_core::saved_rational::ExactDisplayIntent)>,
}

#[derive(Clone, Debug)]
enum ReadSlot {
    Number,
    Rational(ddonirang_core::saved_rational::ExactDisplayIntent),
    Integer(i64),
    Counter,
    Alias(String, NodeId),
    Nested(Vec<ReadSlot>),
}

impl ReadSlot {
    fn leaf(expr: &Expr, aliases: &BTreeMap<String, NodeId>, read: &impl Fn(&Expr) -> bool) -> Option<Self> {
        match &expr.kind {
            ExprKind::Literal(Literal::Fixed64(n)) if n.frac_part() == 0 =>
                Some(ReadSlot::Integer(n.int_part() as i64)),
            ExprKind::Literal(Literal::Int(n)) => Some(ReadSlot::Integer(*n)),
            ExprKind::Var(name) => aliases.get(name)
                .map(|root| ReadSlot::Alias(name.clone(), *root)),
            _ if read(expr) => Some(ReadSlot::Number),
            _ if expr.numeric_literal_source.as_ref().is_some_and(|s| s.is_decimal())
                || matches!(&expr.kind, ExprKind::Literal(Literal::ExactDecimal { .. })) =>
                Some(ReadSlot::Rational(ddonirang_core::saved_rational::ExactDisplayIntent::Decimal)),
            ExprKind::Infix { left, op, right } if op == "/"
                && matches!(left.kind, ExprKind::Literal(_))
                && matches!(right.kind, ExprKind::Literal(_)) =>
                Some(ReadSlot::Rational(ddonirang_core::saved_rational::ExactDisplayIntent::Fraction)),
            _ => None,
                                    }
    }


    fn from_source(expr: &Expr, depth: usize, leaf: &impl Fn(&Expr) -> Option<Self>) -> Option<Self> {
        match &expr.kind {
            ExprKind::CollectionConstructor { elements } if depth > 0 && !elements.is_empty() =>
                elements.iter().map(|item| Self::from_source(item, depth - 1, leaf))
                    .collect::<Option<Vec<_>>>().map(Self::Nested),
            _ => leaf(expr),
        }
    }


    fn has_read(&self) -> bool {
        match self {
            Self::Number | Self::Rational(_) | Self::Alias(..) => true,
            Self::Integer(_) | Self::Counter => false,
            Self::Nested(items) => items.iter().any(Self::has_read),
        }
    }
}

#[derive(Clone, Debug)]
enum ReadNumbers {
    List(Vec<ReadSlot>),
    Pack(BTreeSet<String>),
}

// An inferred exact slot owns the stored copy. Its initializer and each
// whole-value producer keep their own checked numeric types.
fn exact_slot_write(
    plan: Option<&crate::numeric_constraint_plan::NumericConstraintPlan>,
    binding: &Binding, target: &Expr, value: &Expr,
) -> bool {
    let Some(plan) = plan else { return false; };
    if !plan.inferred_exact_storage.contains(&binding.root)
        || !matches!(&binding.kind, Some(RecordFieldType::Named { name }) if name == "정확수")
        || !matches!(&target.kind, ExprKind::Var(_))
        || plan.local_write_targets.contains(&target.id)
        || plan.equation_results.contains(&value.id)
    {
        return false;
    }
    let scalar = |site: NodeId| match plan.stored_type(&site) {
        Some(RecordFieldType::Named { name }) => matches!(name.as_str(), "바른수" | "나눔수" | "정확수"),
        Some(_) => false,
        None => matches!(plan.expressions.get(&site),
            Some(TypeRef::Named(name)) if matches!(name.as_str(), "바른수" | "나눔수" | "정확수")),
    };
    scalar(target.id) && scalar(value.id)
}

impl TupleSavedTypePlan {
    pub(crate) fn compile(program: &CanonProgram, entry: Option<&str>, entry_first: bool, world_decls: &HashSet<String>, records: &RecordSchemas,
        numeric: Option<&crate::numeric_constraint_plan::NumericConstraintPlan>,nominals:&BTreeMap<String,(u8,[u8;32])>) -> Self {
        let mut result = Self::default();
        let mut bindings = BTreeMap::<String, Binding>::new();
        let mut read_roots = BTreeMap::<String, NodeId>::new();
        // One admitted numeric producer feeds execution and persistence. A
        // missing position owner is not re-inferred from spelling or a value.
        let expression_type = |expr: &Expr, bindings: &BTreeMap<String, Binding>, calls: &BTreeMap<String, Option<RecordFieldType>>| {
            let kind=if let Some(plan) = numeric { plan.stored_type(&expr.id).cloned() }
                else { expression_type(expr, bindings, calls) };
            kind.map(|kind|resolve_nominal_type(&kind,nominals))
        };
        let equation_type = |expr:&Expr, bindings:&BTreeMap<String,Binding>| {
            if let Some(plan)=numeric { return plan.equation_results.contains(&expr.id); }
            // Legacy execution dispatches these sealed builtins before source
            // definitions. This is a producer contract, never a Pack-shape test.
            match &expr.kind {
                ExprKind::Var(name)=>bindings.get(name).is_some_and(|binding|binding.equation),
                ExprKind::Call{func,..}=>{
                    let canonical=ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
                    matches!(canonical,"방정식풀기"|"다항식.풀기")
                        && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some())
                },
                _=>false,
            }
        };
        // Same admitted compilation, declaration-owned result TypeRef only.
        // A successful call validates its pins/result in the common evaluator;
        // neither runtime shape nor a coarse Number label issues this type.
        let mut call_results = BTreeMap::<String, Option<RecordFieldType>>::new();
        for item in &program.items {
            let ddonirang_lang::TopLevelItem::SeedDef(seed) = item;
            let kind = seed.result_type.as_ref()
                .and_then(|kind| record_type_identity(kind, records).ok()).map(|kind|resolve_nominal_type(&kind,nominals));
            for name in seed.callable_surface_names() {
                // eval_call dispatches sealed builtins before ordinary source
                // definitions. A same-spelled declaration cannot certify the
                // result of a different callable owner.
                let canonical = ddonirang_lang::stdlib::canonicalize_stdlib_alias(&name);
                let ordinary = crate::work_cost::builtin_work_cost_rule(canonical)
                    .is_ok_and(|rule| rule.is_none());
                let kind = if ordinary { kind.clone() } else { None };
                if call_results.contains_key(&name) { call_results.insert(name, None); }
                else { call_results.insert(name, kind); }
            }
        }
        let entry_body = program.items.iter().find_map(|item| {
            let ddonirang_lang::TopLevelItem::SeedDef(seed) = item;
            (Some(seed.canonical_name.as_str()) == entry).then_some(seed.body.as_ref()).flatten()
        });
        let mut statements = Vec::new();
        // Reuse the parser's exact relocation ownership, not a seed-name or
        // value-shape guess. Named entries still initialize authored 채비.
        for item in &program.items {
            let ddonirang_lang::TopLevelItem::SeedDef(seed)=item;
            if Some(seed.canonical_name.as_str())==entry {continue;}
            if let Some(body)=&seed.body {
                statements.extend(body.stmts.iter().filter(|stmt|seed.is_relocated_top_level_setup(stmt)));
            }
        }
        if entry_first { statements.extend(entry_body.into_iter().flat_map(|body| body.stmts.iter())); }
        statements.extend(program.root_stmts.iter());
        if !entry_first { statements.extend(entry_body.into_iter().flat_map(|body| body.stmts.iter())); }
        result.root_writes = statements.iter().filter_map(|stmt| match stmt {
            Stmt::Mutate { target: Expr { kind: ExprKind::Var(name), .. }, .. } => Some(name.clone()),
            _ => None,
        }).collect();
            let read_number = |expr: &Expr, bindings: &BTreeMap<String, Binding>| {
                let Some(plan) = numeric else { return false };
                let ExprKind::Call { func, args } = &expr.kind else { return false };
                let name = crate::numeric_constraint_plan::builtin_candidate_name(program, expr.id, func);
                let course_read = name == ddonirang_lang::stdlib::vc17::SUJARO_CALL_TAIL
                    && program.origin.vc17_named_calls.get(&expr.id)
                        == Some(&ddonirang_lang::stdlib::vc17::Definition::Sujaro);
                (name == ddonirang_lang::stdlib::builtin_registry::숫자로 || course_read)
                    && args.len() == 1 && !bindings.contains_key(func)
                    && !call_results.contains_key(func) && !call_results.contains_key(name)
                    && !plan.source_calls.contains_key(&expr.id)
                    && !program.origin.authored_call_candidates.contains_key(&expr.id)
                    && !program.origin.registered_call_candidates.contains_key(&expr.id)
            };
        for &stmt in &statements {
            match stmt {
                Stmt::DeclBlock { items, .. } => for item in items {
                    if matches!(item.type_ref, TypeRef::Infer)
                        && program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    {
                        if let (Some(value), Some(_)) = (&item.value, numeric) {
                            let read = |expr: &Expr| read_number(expr, &bindings);
                            if read(value) { read_roots.insert(item.name.clone(), item.id); }
                            let shape = match &value.kind {
                                ExprKind::CollectionConstructor { elements } => {
                                    let slot = |expr: &Expr| ReadSlot::leaf(expr, &read_roots, &read);
                                    let slots = elements.iter().map(|expr| ReadSlot::from_source(expr, 3, &slot))
                                        .collect::<Option<Vec<_>>>();
                                    slots.filter(|rows| rows.iter().any(ReadSlot::has_read)).map(ReadNumbers::List)
                                }
                                ExprKind::Pack { fields }
                                    if !fields.is_empty() && fields.iter().all(|(_, expr)| read(expr)) =>
                                    Some(ReadNumbers::Pack(fields.iter().map(|(key, _)| key.clone()).collect())),
                                _ => None,
                            };
                            if let Some(shape) = shape {
                                result.read_numbers.insert(item.name.clone(), (item.id, shape));
                            }
                        }
                    }
                    let kind = if matches!(item.type_ref, TypeRef::Infer) {
                        if numeric.is_some_and(|plan| plan.inferred_exact_storage.contains(&item.id)) {
                            Some(RecordFieldType::Named { name: "정확수".into() })
                        } else {
                            item.value.as_ref().and_then(|expr| expression_type(expr, &bindings, &call_results))
                        }
                    } else { record_type_identity(&item.type_ref, records).ok().map(|kind|resolve_nominal_type(&kind,nominals)) };
                    if program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                        if let Some(value) = &item.value {
                            let whole = |arg: &Expr| matches!(&arg.kind,
                                ExprKind::Literal(Literal::Int(_)) | ExprKind::Literal(Literal::ExactInteger { .. }))
                                || matches!(&arg.kind, ExprKind::Literal(Literal::Fixed64(n)) if n.frac_part() == 0);
                            let division = |expr: &Expr| matches!(&expr.kind,
                                ExprKind::Infix { left, op, right } if op == "/" && whole(left) && whole(right));
                            let fraction = match &value.kind {
                                ExprKind::Call { func, args } if args.len() == 1 => {
                                    func == ddonirang_lang::ast::RATIONAL_CONVERSION_FORM
                                        || (func == ddonirang_lang::stdlib::builtin_registry::수
                                            && division(&args[0].expr)
                                            && !bindings.contains_key(func) && !call_results.contains_key(func)
                                            && numeric.is_some_and(|plan| !plan.source_calls.contains_key(&value.id))
                                            && !program.origin.authored_call_candidates.contains_key(&value.id)
                                            && !program.origin.registered_call_candidates.contains_key(&value.id))
                                }
                                _ => division(value),
                            };
                            use ddonirang_core::saved_rational::ExactDisplayIntent as Intent;
                            let decimal = |expr: &Expr| expr.numeric_literal_source.as_ref()
                                .is_some_and(|source| source.is_decimal())
                                || matches!(&expr.kind, ExprKind::Literal(Literal::ExactDecimal { .. }));
                            let literal_intent = |expr: &Expr| {
                                if division(expr) { Some(Intent::Fraction) }
                                else if decimal(expr) { Some(Intent::Decimal) }
                                else if whole(expr) { Some(Intent::Neutral) }
                                else { None }
                            };
                            let intent = if fraction {
                                Some(Intent::Fraction)
                            } else if read_number(value, &bindings) {
                                Some(Intent::Neutral)
                            } else if let ExprKind::Suffix { value: operand, at: ddonirang_lang::AtSuffix::Unit(_), .. } = &value.kind {
                                literal_intent(operand)
                            } else if let ExprKind::Infix { left, op, right } = &value.kind {
                                if matches!(op.as_str(), "+" | "-" | "*" | "/") {
                                    literal_intent(left).zip(literal_intent(right))
                                        .map(|(a, b)| a.combine(b, op == "/"))
                                } else { None }
                            } else {
                                literal_intent(value)
                            };
                            if let Some(intent) = intent {
                                result.scalar_display.insert(item.name.clone(), (item.id, intent));
                            }
                        }
                    }
                    if bindings.contains_key(&item.name) { result.rejected.insert(item.name.clone()); }
                    let binding = Binding { root: item.id, kind, equation:item.value.as_ref().is_some_and(|expr|equation_type(expr,&bindings)) };
                    bindings.insert(item.name.clone(), binding.clone());
                    // The existing DeclBlock evaluator sends every initialized
                    // item through set_resource, including the grouped items
                    // whose names are not in the lifecycle-prefix name set.
                    if let Some(value) = &item.value {
                        result.write_whole_value(item.id, &item.name, &binding, value, numeric);
                    }
                    if let Some(expr) = &item.value { reject_nested_writes(expr, &mut result.rejected); }
                },
                Stmt::DerivedBinding {id,name,value,..}=>{
                    let kind=expression_type(value,&bindings,&call_results);
                    let equation=equation_type(value,&bindings);
                    let binding=if let Some(previous)=bindings.get(name) {
                        if previous.kind!=kind || previous.equation!=equation {result.rejected.insert(name.clone());}
                        previous.clone()
                    }else{Binding{root:*id,kind,equation}};
                    bindings.insert(name.clone(),binding.clone());
                    result.write(*id,name,&binding);
                    reject_nested_writes(value,&mut result.rejected);
                }
                Stmt::Definition { id, name, type_ref, value, .. } => {
                    let kind = if matches!(type_ref, TypeRef::Infer) { expression_type(value, &bindings, &call_results) }
                        else { record_type_identity(type_ref, records).ok().map(|kind|resolve_nominal_type(&kind,nominals)) };
                    if bindings.contains_key(name) { result.rejected.insert(name.clone()); }
                    let binding = Binding { root: *id, kind, equation:equation_type(value,&bindings) };
                    bindings.insert(name.clone(), binding.clone());
                    if world_decls.contains(name) {
                        result.write_whole_value(*id, name, &binding, value, numeric);
                    }
                    reject_nested_writes(value, &mut result.rejected);
                }
                Stmt::Mutate { id, target, value, deferred, keep_on_failure, .. } => {
                    let Some(name) = root_name(target) else { continue; };
                    let expression = expression_type(value, &bindings, &call_results);
                    let equation=equation_type(value,&bindings);
                    if !bindings.contains_key(name) {
                        let binding = result.block_roots.get(name)
                            .filter(|root| !equation && root.kind.is_some()
                                && numeric.is_some_and(|plan| plan.stored_type(&target.id) == root.kind.as_ref())).cloned()
                            .unwrap_or(Binding { root: *id, kind: expression.clone(), equation });
                        bindings.insert(name.to_owned(), binding);
                    }
                    let binding = &bindings[name];
                    // A replacement preserves the root descriptor only when
                    // the selected positions have exactly the RHS descriptor.
                    let expected = expression_type(target, &bindings, &call_results);
                    let whole_value = matches!(target.kind, ExprKind::Var(_)) && !*deferred && keep_on_failure.is_none();
                    let same_broad_producer = whole_value && result.matches_integer_producer(name, binding, value, numeric);
                    let exact_copy = whole_value && exact_slot_write(numeric, binding, target, value);
                    if binding.equation!=equation || (equation && !matches!(target.kind,ExprKind::Var(_)))
                        || (!equation && !exact_copy && (expression.is_none() || expected!=expression)) {
                        if same_broad_producer {
                            result.runtime_rejected.insert(name.to_owned());
                        } else {
                            result.rejected.insert(name.to_owned());
                        }
                    }
                    if whole_value {
                        result.write_whole_value(*id, name, binding, value, numeric);
                    } else {
                        result.write(*id, name, binding);
                    }
                    reject_nested_writes(value, &mut result.rejected);
                }
                Stmt::ForEach { .. } | Stmt::If { .. } | Stmt::While { .. } | Stmt::Repeat { .. } | Stmt::Choose { .. } | Stmt::SumMatch { .. } | Stmt::Try { .. } | Stmt::Contract { .. } | Stmt::RequiredBlock { .. }
                    if numeric.is_some() && block_locals(std::slice::from_ref(stmt), &bindings, world_decls).is_some() => {
                    let mut locals = block_locals(std::slice::from_ref(stmt), &bindings, world_decls).expect("checked block");
                    result.record_block_writes(std::slice::from_ref(stmt), &bindings, &mut locals,
                        world_decls, numeric.unwrap(), nominals);
                }
                Stmt::Hook {kind:ddonirang_lang::HookKind::EveryMadi | ddonirang_lang::HookKind::EveryNMadi(_) | ddonirang_lang::HookKind::Start,body,..}
                    if numeric.is_some() && block_locals(&body.stmts, &bindings, world_decls).is_some() => {
                    // A local binding holds a value, so it cannot alias or write
                    // the root. The numeric plan still has to prove both the
                    // assignment target and RHS at their sites.
                    let mut locals = block_locals(&body.stmts, &bindings, world_decls).expect("checked hook");
                    let mut hidden = Vec::new();
                    for child in &body.stmts {
                        // From here to the end of the body the name is the local
                        // one, so it must not lend the world name's kind.
                        if let Stmt::Definition { name, value, reaction: None, .. } = child {
                            if let Some(binding) = bindings.remove(name) { hidden.push((name.clone(), binding)); }
                            reject_nested_writes(value, &mut result.rejected);
                            continue;
                        }
                        if matches!(child, Stmt::ForEach { .. } | Stmt::If { .. } | Stmt::While { .. } | Stmt::Repeat { .. } | Stmt::Choose { .. } | Stmt::SumMatch { .. } | Stmt::Try { .. } | Stmt::Contract { .. } | Stmt::RequiredBlock { .. }) {
                            result.record_block_writes(std::slice::from_ref(child), &bindings, &mut locals,
                                world_decls, numeric.unwrap(), nominals);
                            continue;
                        }
                        let mut supplied=false;
                        if let Stmt::Mutate{target,value,deferred:false,..}=child {
                            if numeric.is_some_and(|plan| plan.local_write_targets.contains(&target.id)) {
                                reject_nested_writes(target, &mut result.rejected);
                                reject_nested_writes(value, &mut result.rejected);
                                continue;
                            }
                        }
                        if let Stmt::Mutate{id,target,value,deferred:false,keep_on_failure,..}=child {
                            if let ExprKind::Var(name)=&target.kind {
                                let target_kind = expression_type(target, &bindings, &call_results);
                                let value_kind = expression_type(value, &bindings, &call_results);
                                if !bindings.contains_key(name) && !world_decls.contains(name)
                                    && numeric.is_some_and(|plan| plan.implicit_world_hook_bindings.contains(id))
                                    && target_kind == value_kind
                                    && matches!(&target_kind, Some(RecordFieldType::Named { name })
                                        if matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name), "바른수" | "나눔수" | "정확수"))
                                {
                                    // This first write introduces the world slot; the admitted
                                    // numeric producer proves it is neither a local nor a capture.
                                    let binding = Binding { root: *id, kind: target_kind.clone(), equation: false };
                                    bindings.insert(name.clone(), binding);
                                }
                                if let Some(binding)=bindings.get(name) {
                                    // Only a complete, same-length replacement by direct readers.
                                    if matches!(stmt, Stmt::Hook { kind: ddonirang_lang::HookKind::EveryMadi, .. })
                                        && keep_on_failure.is_none()
                                        && result.read_numbers.get(name).is_some_and(|(root, shape)|
                                            *root == binding.root && matches!(shape, ReadNumbers::List(slots)
                                                if !slots.is_empty() && slots.iter().all(|slot| matches!(slot, ReadSlot::Number))
                                                    && matches!(&value.kind, ExprKind::CollectionConstructor { elements }
                                                        if elements.len() == slots.len()
                                                            && elements.iter().all(|expr| read_number(expr, &bindings)))))
                                    {
                                        result.write(*id, name, binding);
                                        result.read_replacements.insert(*id, name.clone());
                                        continue;
                                    }
                                    let exact_number=matches!(&binding.kind,Some(RecordFieldType::Named{name})
                                        if matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name),"바른수" | "나눔수" | "정확수"));
                                    let root_owned = (binding.root == *id && numeric.is_some_and(|plan|
                                        plan.implicit_world_hook_bindings.contains(id)))
                                        || result.rows.get(name).is_some_and(|row| row.root == binding.root);
                                    let same_broad_producer = keep_on_failure.is_none() && result.matches_integer_producer(name, binding, value, numeric);
                                    let existing_write = exact_number && target_kind == binding.kind && value_kind == binding.kind;
                                    if root_owned && !binding.equation && (same_broad_producer || existing_write) {
                                        if same_broad_producer && !existing_write { result.runtime_rejected.insert(name.clone()); }
                                        result.write_whole_value(*id,name,binding,value,numeric);
                                        reject_nested_writes(value,&mut result.rejected);
                                        supplied=true;
                                    }
                                }
                            }
                        }
                        // Any other write to an existing world owner follows the
                        // same descriptor proof as a write inside a block.
                        if !supplied {
                            if let Stmt::Mutate{id,target,value,deferred:false,keep_on_failure:None,..}=child {
                                if (root_name(target).is_some_and(|name| bindings.contains_key(name))
                                        || numeric.is_some_and(|plan| plan.implicit_world_hook_bindings.contains(id)))
                                    && result.record_block_write(*id, target, value, &mut bindings, &[], world_decls, numeric.unwrap(), nominals) {
                                    reject_nested_writes(target, &mut result.rejected);
                                    reject_nested_writes(value, &mut result.rejected);
                                    supplied = true;
                                }
                            }
                        }
                        if !supplied {reject_statement_writes(child,&mut result.rejected);}
                    }
                    bindings.extend(hidden);
                }
                _ => reject_statement_writes(stmt, &mut result.rejected),
            }
        }
        // Root bindings and the explicitly supplied rational conditional/tick writes above.
        // Every other possible world write still invalidates the affected root.
        let result_places = owned_result_place_uses(program);
        let empty_results = HashSet::new();
        for item in &program.items {
            let ddonirang_lang::TopLevelItem::SeedDef(seed) = item;
            if Some(seed.canonical_name.as_str()) == entry { continue; }
            if let Some(body) = &seed.body {
                let local_results = seed.result_type.as_ref().and_then(|_| result_places.get(&(
                    seed.canonical_name.as_str(), seed.span.start, seed.span.end,
                ))).unwrap_or(&empty_results);
                // A write to a name of the callable's own is not a world write.
                let mut local_results = local_results.clone();
                if let Some(plan) = numeric {
                    local_results.extend(plan.local_write_targets.iter().copied());
                    // A fraction kept in the world has no carrier but its kind,
                    // so a write that is proved to have the same one is supplied.
                    result.record_callable_writes(&body.stmts, world_decls, plan, nominals, &mut local_results);
                }
                for stmt in &body.stmts {
                    if !seed.is_relocated_top_level_setup(stmt) {
                        reject_writes(Scan::Stmt(stmt), &mut result.rejected, &local_results);
                    }
                }
            }
        }
        // Only one unshadowed world declaration and one unconditional tick hook.
        // No inferred shape from the saved values, no cross-frame provenance.
        let only_setup = match program.items.as_slice() {
            [] => true,
            [ddonirang_lang::TopLevelItem::SeedDef(seed)] => seed.params.is_empty()
                && seed.body.as_ref().is_some_and(|body| body.stmts.len() == 1
                    && seed.is_relocated_top_level_setup(&body.stmts[0])),
            _ => false,
        };
        if only_setup {
            if let [Stmt::DeclBlock { items, .. }, Stmt::Hook {
                kind: ddonirang_lang::HookKind::EveryMadi, body, ..
            }] = statements.as_slice() {
                let read = |expr: &Expr| read_number(expr, &bindings)
                    && matches!(&expr.kind, ExprKind::Call { args, .. }
                        if matches!(args[0].expr.kind, ExprKind::Literal(_)));
                let leaf = |expr: &Expr| ReadSlot::leaf(expr, &BTreeMap::new(), &read);
                let (counter, item) = match items.as_slice() {
                    [item] => (None, Some(item)),
                    [counter, item] if counter.name != item.name
                        && matches!(counter.type_ref, TypeRef::Infer)
                        && matches!(counter.value.as_ref().and_then(leaf), Some(ReadSlot::Integer(0))) =>
                        (Some(counter.name.as_str()), Some(item)),
                    _ => (None, None),
                };
                if let Some(item) = item {
                    let name = &item.name;
                    if matches!(item.type_ref, TypeRef::Infer)
                        && result.rows.get(name).is_some_and(|row| row.root == item.id) {
                        if let Some(Expr { kind: ExprKind::CollectionConstructor { elements }, .. }) = &item.value {
                            if let Some(initial) = elements.iter().map(leaf).collect::<Option<Vec<_>>>() {
                                if initial.iter().any(ReadSlot::has_read) {
                                    if let Some(proof) = Self::sequence(name, &initial, &body.stmts, counter, &leaf) {
                                        result.sequence.insert(name.clone(), proof);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        result
    }

    // Each block sees its ancestors' world owners. A name first written in a
    // block is a new world slot, but it is not visible to a sibling or to the
    // enclosing block. An active iteration item never becomes a world slot.
    fn record_block_writes<'a>(
        &mut self,
        stmts: &'a [Stmt],
        bindings: &BTreeMap<String, Binding>,
        active_items: &mut Vec<&'a str>,
        world_decls: &HashSet<String>,
        numeric: &crate::numeric_constraint_plan::NumericConstraintPlan,
        nominals: &BTreeMap<String, (u8, [u8; 32])>,
    ) {
        let mut local = bindings.clone();
        for stmt in stmts {
            match stmt {
                Stmt::ForEach { item, iterable, body, .. } => {
                    reject_nested_writes(iterable, &mut self.rejected);
                    let mut nested = local.clone();
                    nested.remove(item);
                    active_items.push(item);
                    self.record_block_writes(&body.stmts, &nested, active_items, world_decls, numeric, nominals);
                    active_items.pop();
                }
                Stmt::If { condition, then_body, else_body, .. } => {
                    reject_nested_writes(condition, &mut self.rejected);
                    self.record_block_writes(&then_body.stmts, &local, active_items, world_decls, numeric, nominals);
                    if let Some(body) = else_body {
                        self.record_block_writes(&body.stmts, &local, active_items, world_decls, numeric, nominals);
                    }
                }
                // A name the arm takes out of the value is the arm's own, like an
                // iteration item.
                Stmt::SumMatch { subject, arms, default_body, .. } => {
                    reject_nested_writes(subject, &mut self.rejected);
                    for arm in arms {
                        let mut nested = local.clone();
                        for binder in &arm.binder { nested.remove(&binder.pin); active_items.push(&binder.pin); }
                        self.record_block_writes(&arm.body.stmts, &nested, active_items, world_decls, numeric, nominals);
                        active_items.truncate(active_items.len() - arm.binder.len());
                    }
                    if let Some(body) = default_body {
                        self.record_block_writes(&body.stmts, &local, active_items, world_decls, numeric, nominals);
                    }
                }
                // 그것 and 까닭 are the body's own names, like an iteration item.
                Stmt::Try { action, body, .. } => {
                    reject_nested_writes(action, &mut self.rejected);
                    let mut nested = local.clone();
                    for name in ["그것", "까닭"] { nested.remove(name); active_items.push(name); }
                    self.record_block_writes(&body.stmts, &nested, active_items, world_decls, numeric, nominals);
                    active_items.truncate(active_items.len() - 2);
                }
                Stmt::Contract { condition, then_body, else_body, .. } => {
                    reject_nested_writes(condition, &mut self.rejected);
                    if let Some(body) = then_body {
                        self.record_block_writes(&body.stmts, &local, active_items, world_decls, numeric, nominals);
                    }
                    self.record_block_writes(&else_body.stmts, &local, active_items, world_decls, numeric, nominals);
                }
                // Each branch sees the same owners as an 이면 branch does.
                Stmt::Choose { branches, else_body, .. } => {
                    for branch in branches {
                        reject_nested_writes(&branch.condition, &mut self.rejected);
                        self.record_block_writes(&branch.body.stmts, &local, active_items, world_decls, numeric, nominals);
                    }
                    self.record_block_writes(&else_body.stmts, &local, active_items, world_decls, numeric, nominals);
                }
                Stmt::While { condition, body, .. } => {
                    reject_nested_writes(condition, &mut self.rejected);
                    self.record_block_writes(&body.stmts, &local, active_items, world_decls, numeric, nominals);
                }
                Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } =>
                    self.record_block_writes(&body.stmts, &local, active_items, world_decls, numeric, nominals),
                Stmt::Mutate { target, value, deferred: false, .. } if numeric.local_write_targets.contains(&target.id) => {
                    reject_nested_writes(target, &mut self.rejected);
                    reject_nested_writes(value, &mut self.rejected);
                }
                Stmt::Mutate { id, target, value, deferred: false, keep_on_failure: None, .. }
                    if self.record_block_write(*id, target, value, &mut local, active_items, world_decls, numeric, nominals) => {
                    reject_nested_writes(target, &mut self.rejected);
                    reject_nested_writes(value, &mut self.rejected);
                }
                _ => reject_statement_writes(stmt, &mut self.rejected),
            }
        }
    }

    fn record_callable_writes(
        &mut self,
        stmts: &[Stmt],
        world_decls: &HashSet<String>,
        numeric: &crate::numeric_constraint_plan::NumericConstraintPlan,
        nominals: &BTreeMap<String, (u8, [u8; 32])>,
        supplied: &mut HashSet<NodeId>,
    ) {
        let mut rows = self.rows.clone();
        let mut pending: Vec<&Stmt> = stmts.iter().collect();
        while let Some(stmt) = pending.pop() {
            match stmt {
                Stmt::ForEach { body, .. } | Stmt::While { body, .. } | Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } => pending.extend(body.stmts.iter()),
                Stmt::If { then_body, else_body, .. } => {
                    pending.extend(then_body.stmts.iter());
                    if let Some(body) = else_body { pending.extend(body.stmts.iter()); }
                }
                Stmt::Choose { branches, else_body, .. } => {
                    pending.extend(else_body.stmts.iter());
                    for branch in branches { pending.extend(branch.body.stmts.iter()); }
                }
                Stmt::SumMatch { arms, default_body, .. } => {
                    for arm in arms { pending.extend(arm.body.stmts.iter()); }
                    if let Some(body) = default_body { pending.extend(body.stmts.iter()); }
                }
                // An alert an 임자 receives is answered by one more body.
                Stmt::Definition { reaction: Some(_), value, .. } => {
                    if let ExprKind::Thunk(body) = &value.kind { pending.extend(body.stmts.iter()); }
                }
                Stmt::Try { body, .. } | Stmt::Receive { body, .. } => pending.extend(body.stmts.iter()),
                Stmt::Contract { then_body, else_body, .. } => {
                    pending.extend(else_body.stmts.iter());
                    if let Some(body) = then_body { pending.extend(body.stmts.iter()); }
                }
                Stmt::Mutate { id, target, value, deferred: false, keep_on_failure: None, .. }
                    if !supplied.contains(&target.id)
                        && root_name(target).is_some_and(|name| match rows.get(name) {
                            Some(row) if exact_slot_write(Some(numeric), row, target, value) => true,
                            Some(row) => row.kind.as_ref().is_some_and(|kind| {
                                // A world integer can cross from Fixed64 to IntegerV1.
                                // Keep the same source proof required for fraction writes.
                                (matches!(&target.kind, ExprKind::FieldAccess { .. })
                                    && matches!(kind, RecordFieldType::Record { .. }))
                                    || holds_fraction(kind) || matches!(kind, RecordFieldType::Named { name }
                                    if name == "바른수")
                            }),
                            None => numeric.formula_bindings.contains(id),
                        })
                        && self.record_block_write(*id, target, value, &mut rows, &[], world_decls, numeric, nominals) => {
                    supplied.insert(target.id);
                }
                _ => {}
            }
        }
    }

    // One write needs the same descriptor at its target and its value. It is
    // never inferred from the runtime value.
    fn record_block_write(
        &mut self,
        id: NodeId,
        target: &Expr,
        value: &Expr,
        local: &mut BTreeMap<String, Binding>,
        active_items: &[&str],
        world_decls: &HashSet<String>,
        numeric: &crate::numeric_constraint_plan::NumericConstraintPlan,
        nominals: &BTreeMap<String, (u8, [u8; 32])>,
    ) -> bool {
        let Some(root) = selection_root(target) else { return false; };
        let ExprKind::Var(name) = &root.kind else { unreachable!("selection root is a variable") };
        if active_items.contains(&name.as_str()) { return false; }
        let whole = root.id == target.id;
        let kind = numeric.stored_type(&target.id);
        let same_kind = kind.is_some() && (kind == numeric.stored_type(&value.id) || numeric.integer_widenings.contains(&value.id))
            && !numeric.equation_results.contains(&value.id);
        if let Some(binding) = local.get(name).cloned() {
            if whole && self.matches_integer_producer(name, &binding, value, Some(numeric)) {
                self.runtime_rejected.insert(name.clone());
                self.write_whole_value(id, name, &binding, value, Some(numeric));
                return true;
            }
            let admitted = if whole { binding.kind.as_ref().is_some_and(block_value_kind) }
                else { binding.kind.as_ref().is_some_and(|kind| matches!(kind, RecordFieldType::Tuple { .. })
                    || (matches!(&target.kind, ExprKind::FieldAccess { .. }) && matches!(kind, RecordFieldType::Record { .. }))
                    || block_value_kind(kind)) };
            let exact_copy = whole && exact_slot_write(Some(numeric), &binding, target, value);
            if !admitted || binding.equation
                || !self.rows.get(name).is_some_and(|row| row.root == binding.root)
                || (!exact_copy && (!same_kind || numeric.stored_type(&root.id) != binding.kind.as_ref())) {
                return false;
            }
            self.write(id, name, &binding);
            return true;
        }
        let introduced = whole && same_kind && !world_decls.contains(name)
            && kind.is_some_and(|kind| block_value_kind(kind) && resolve_nominal_type(kind, nominals) == *kind)
            && (numeric.bindings.keys().any(|owner| owner.declaration == id) || numeric.formula_bindings.contains(&id)
                || numeric.implicit_world_hook_bindings.contains(&id) || self.root_writes.contains(name));
        if !introduced { return false; }
        let binding = self.block_roots.get(name).filter(|root| root.kind.as_ref() == kind).cloned()
            .unwrap_or(Binding { root: id, kind: kind.cloned(), equation: false });
        self.block_roots.entry(name.clone()).or_insert_with(|| binding.clone());
        self.write(id, name, &binding);
        local.insert(name.clone(), binding);
        true
    }

    // A broad declaration alone does not establish a numeric role. The
    // admitted producer supplies a separate physical descriptor, and every
    // possible whole-root write must preserve it. Unknown/nested writes
    // revoke the proof through the existing rejection or write boundary.
    fn integer_producer(binding: &Binding, value: &Expr,
        numeric: Option<&crate::numeric_constraint_plan::NumericConstraintPlan>) -> Option<RecordFieldType> {
        use crate::numeric_constraint_plan::NumericKind;
        if binding.equation || !matches!(&binding.kind,
            Some(RecordFieldType::Named { name }) if name == "값") { return None; }
        let plan = numeric?;
        let kind = if plan.literals.get(&value.id) == Some(&NumericKind::Integer) {
            RecordFieldType::Named { name: "바른수".into() }
        } else { plan.stored_type(&value.id)?.clone() };
        let mut pending = vec![&kind];
        while let Some(item) = pending.pop() {
            match item {
                RecordFieldType::Named { name } if name == "바른수" => {},
                RecordFieldType::Applied { name, args } if matches!((name.as_str(), args.len()),
                    ("차림" | "모음", 1) | ("짝맞춤", 2)) => pending.extend(args),
                _ => return None,
            }
        }
        Some(kind)
    }

    fn matches_integer_producer(&self, name: &str, binding: &Binding, value: &Expr,
        numeric: Option<&crate::numeric_constraint_plan::NumericConstraintPlan>) -> bool {
        self.rows.get(name).is_some_and(|row| row.root == binding.root)
            && self.integer_producers.get(name).is_some_and(|expected|
                Self::integer_producer(binding, value, numeric).as_ref() == Some(expected))
    }

    fn write_whole_value(&mut self, site: NodeId, name: &str, binding: &Binding,
        value: &Expr, numeric: Option<&crate::numeric_constraint_plan::NumericConstraintPlan>) {
        let candidate = Self::integer_producer(binding, value, numeric);
        let retain = match self.rows.get(name) {
            None => true,
            Some(row) => row.root == binding.root && candidate.is_some()
                && candidate.as_ref() == self.integer_producers.get(name),
        };
        self.write(site, name, binding);
        if retain {
            if let Some(kind) = candidate { self.integer_producers.insert(name.to_owned(), kind); }
        }
    }

    fn write(&mut self, site: NodeId, name: &str, binding: &Binding) {
        if self.rows.contains_key(name) { self.integer_producers.remove(name); }
        if let Some(previous) = self.rows.get(name) {
            if previous.root != binding.root || previous.kind != binding.kind || previous.equation!=binding.equation { self.rejected.insert(name.to_owned()); }
        } else { self.rows.insert(name.to_owned(), binding.clone()); }
        if let Some(previous) = self.writes.insert(site, (name.to_owned(), binding.root)) {
            if previous != (name.to_owned(), binding.root) { self.rejected.insert(name.to_owned()); }
        }
    }

    fn sequence(name: &str, initial: &[ReadSlot], body: &[Stmt], counter: Option<&str>,
        leaf: &impl Fn(&Expr) -> Option<ReadSlot>) -> Option<(Vec<ReadSlot>, Option<ReadSlot>)> {
        let variable = |expr: &Expr| matches!(&expr.kind, ExprKind::Var(tag) if tag == name);
        let count = |expr: &Expr| matches!(&expr.kind, ExprKind::Var(tag) if Some(tag.as_str()) == counter);
        let mut slots = initial.to_vec();
        let mut tail = None;
        let body = if counter.is_some() {
            let [Stmt::Mutate { target, value, deferred: false, keep_on_failure: None, .. },
                Stmt::Show { expr, .. }, rest @ ..] = body else { return None };
            let ExprKind::Infix { left, op, right } = &value.kind else { return None };
            if !count(target) || !count(left) || op != "+" || !variable(expr)
                || !matches!(leaf(right), Some(ReadSlot::Integer(1))) { return None; }
            rest
        } else { body };
        let body = match body {
            [Stmt::If { condition, then_body, else_body: None, .. }] => {
                // The runtime lowers a Boolean condition to a single-expression
                // thunk. A larger body may have effects and cannot prove a write.
                let condition = match &condition.kind {
                    ExprKind::Eval { thunk, mode: ddonirang_lang::ast::ThunkEvalMode::Bool } => {
                        let ExprKind::Thunk(body) = &thunk.kind else { return None };
                        let [Stmt::Expr { expr, .. }] = body.stmts.as_slice() else { return None };
                        expr
                    }
                    _ => condition,
                };
                let ExprKind::Infix { left, op, right } = &condition.kind else { return None };
                // A zero-based counter incremented before the test writes on
                // the first tick, and there are no other writes to this list.
                let first_tick = count(left) && matches!(leaf(right), Some(ReadSlot::Integer(1)));
                let always = matches!((leaf(left), leaf(right)),
                    (Some(ReadSlot::Integer(a)), Some(ReadSlot::Integer(b))) if a == b);
                if op != "==" || !(first_tick || always) { return None; }
                &then_body.stmts
            }
            _ => body,
        };
        for statement in body {
            let Stmt::Mutate { target, value, deferred: false, keep_on_failure: None, .. } = statement
                else { return None };
            if variable(target) {
                match &value.kind {
                    ExprKind::CollectionConstructor { elements } => {
                        slots = elements.iter().map(leaf).collect::<Option<Vec<_>>>()?;
                        tail = None;
                    }
                    ExprKind::Call { func, args } if func == "추가" && args.len() == 2
                        && variable(&args[0].expr) && body.len() == 1 => {
                        let item = leaf(&args[1].expr)?;
                        if !matches!(item, ReadSlot::Integer(_)) { return None; }
                        tail = Some(item);
                    }
                    _ => return None,
                }
            } else if let ExprKind::SelectionPlace { target, index } = &target.kind {
                if !variable(target) || body.len() != 1 { return None; }
                let ReadSlot::Integer(i) = leaf(index)? else { return None };
                *slots.get_mut(usize::try_from(i).ok()?)? = if count(value) { ReadSlot::Counter } else { leaf(value)? };
            } else { return None; }
        }
        if body.is_empty() { return None; }
        Some((slots, tail))
    }

    fn sequence_slots(&self, name: &str, items: &[ddonirang_core::platform::ResourceValue])
        -> Option<&[ReadSlot]> {
        let (slots, tail) = self.sequence.get(name)?;
        let rest = items.get(slots.len()..)?;
        if !slots.iter().zip(items).all(|(slot, item)| self.accepts_read_slot(slot, item))
            || !rest.iter().all(|item| tail.as_ref().is_some_and(|slot| self.accepts_read_slot(slot, item))) {
            return None;
        }
        Some(slots)
    }

    fn accepts_read_slot(&self, slot: &ReadSlot, item: &ddonirang_core::platform::ResourceValue) -> bool {
        use ddonirang_core::platform::ResourceValue as V;
        let scalar = matches!(item, V::RationalV1(_))
            || matches!(item, V::Fixed64(n) if n.frac_part() == 0);
        match slot {
            ReadSlot::Number => scalar,
            ReadSlot::Rational(_) => matches!(item, V::RationalV1(_)),
            ReadSlot::Counter => matches!(item, V::Fixed64(n) if n.frac_part() == 0 && n.int_part() > 0),
            ReadSlot::Integer(expected) => matches!(item, V::Fixed64(n)
                if n.frac_part() == 0 && n.int_part() as i64 == *expected),
            ReadSlot::Alias(name, root) => scalar && !self.rejected.contains(name)
                && !self.root_writes.contains(name)
                && self.rows.get(name).is_some_and(|binding| binding.root == *root)
                && !self.writes.iter().any(|(site, (tag, _))| tag == name && site != root),
            ReadSlot::Nested(slots) => matches!(item, V::List(items) if slots.len() == items.len()
                && slots.iter().zip(items).all(|(slot, item)| self.accepts_read_slot(slot, item))),
        }
    }

    // Ordinary snapshots omit presentation. Recover only the intent guaranteed
    // by the admitted writer, never by a matching ratio or text in the log.
    pub(crate) fn restore_read_display(&self, name: &str, value: &mut ddonirang_core::platform::ResourceValue) -> bool {
        use ddonirang_core::platform::ResourceValue as V;
        use ddonirang_core::saved_rational::ExactDisplayIntent as Intent;
        fn set(value: &mut V, intent: Intent) -> bool {
            if let V::ExactUnitV1(number) = value {
                if number.saved_magnitude().display_intent() == Intent::Legacy {
                    *number = number.with_display_intent(intent);
                    return true;
                }
            }
            if let V::RationalV1(number) = value {
                if number.display_intent() == Intent::Legacy {
                    *number = number.with_display_intent(intent);
                    return true;
                }
            }
            false
        }
        fn reads(value: &mut V) -> bool {
            match value {
                V::List(items) => items.iter_mut().fold(false, |changed, item| reads(item) || changed),
                V::Record { fields, .. } => fields.values_mut().fold(false, |changed, item| reads(item) || changed),
                _ => set(value, Intent::Neutral),
            }
        }
        fn restore_slots(slots: &[ReadSlot], items: &mut [V]) -> bool {
            slots.iter().zip(items).fold(false, |changed, (slot, item)| {
                let updated = match (slot, item) {
                    (ReadSlot::Nested(slots), V::List(items)) => restore_slots(slots, items),
                    (ReadSlot::Rational(intent), item) => set(item, *intent),
                    (_, item) => reads(item),
                };
                changed || updated
            })
        }
        if let V::List(items) = &mut *value {
            if let Some(slots) = self.sequence_slots(name, items) {
                let mut changed = restore_slots(slots, items);
                if let Some(tail) = &self.sequence[name].1 {
                    for item in &mut items[slots.len()..] {
                        changed |= restore_slots(std::slice::from_ref(tail), std::slice::from_mut(item));
                    }
                }
                return changed;
            }
        }
        if self.admits_read_numbers(name, value) {
            if let (Some((_, ReadNumbers::List(slots))), V::List(items)) =
                (self.read_numbers.get(name), &mut *value) {
                return restore_slots(slots, items);
            }
            return reads(value);
        }
        if let Some((root, intent)) = self.scalar_display.get(name) {
            if !self.rejected.contains(name) && !self.rejected.contains("*") && !self.root_writes.contains(name)
                && self.rows.get(name).is_some_and(|binding| binding.root == *root)
                && !self.writes.iter().any(|(site, (tag, _))| tag == name && site != root)
            {
                return set(value, *intent);
            }
        }
        false
    }

    pub(crate) fn admits_read_numbers(&self, name: &str, value: &ddonirang_core::platform::ResourceValue) -> bool {
        use ddonirang_core::platform::ResourceValue as V;
        if let V::List(items) = value {
            if self.sequence_slots(name, items).is_some() { return true; }
        }
        let Some((root, shape)) = self.read_numbers.get(name) else { return false };
        if self.rejected.contains(name) || self.rejected.contains("*") || self.root_writes.contains(name)
            || !self.rows.get(name).is_some_and(|row| row.root == *root)
            || self.writes.iter().any(|(site, (tag, _))| tag == name && site != root
                && self.read_replacements.get(site).is_none_or(|owner| owner != name))
        {
            return false;
        }
        let scalar = |v: &V| matches!(v, V::RationalV1(_))
            || matches!(v, V::Fixed64(n) if n.frac_part() == 0);
        match (shape, value) {
            (ReadNumbers::List(slots), V::List(items)) => items.len() == slots.len()
                && slots.iter().zip(items).all(|(slot, item)| self.accepts_read_slot(slot, item)),
            (ReadNumbers::Pack(keys), V::Record { fields, .. }) =>
                value.is_untyped_pack() && fields.keys().eq(keys.iter()) && fields.values().all(scalar),
            _ => false,
        }
    }

    pub(crate) fn equation_result(&self,name:&str)->bool {
        !self.rejected.contains(name) && !self.rejected.contains("*")
            && self.rows.get(name).is_some_and(|binding|binding.equation)
    }
    pub(crate) fn equation_write(&self,site:NodeId,name:&str)->bool {
        self.equation_result(name) && self.writes.get(&site).is_some_and(|(tag,root)|
            tag==name && self.rows.get(name).is_some_and(|binding|binding.root==*root))
    }
    pub(crate) fn expected(&self, name: &str) -> Option<&RecordFieldType> {
        if self.runtime_rejected.contains(name) { return None; }
        self.storage_expected(name).filter(|kind| !entries_without_kind(kind))
    }

    /// A name that this source writes but gives no common kind to. A name that
    /// the source does not know is not one of these.
    pub(crate) fn written_without_kind(&self, name: &str) -> bool {
        self.expected(name).is_none() && !self.equation_result(name)
            && (self.rejected.contains(name) || self.rows.contains_key(name) || self.block_roots.contains_key(name))
    }

    // A physical representation proof does not authorize a new runtime write.
    pub(crate) fn storage_expected(&self, name: &str) -> Option<&RecordFieldType> {
        if self.rejected.contains(name) || self.rejected.contains("*") { return None; }
        self.rows.get(name)?.kind.as_ref()
    }

    pub(crate) fn integer_storage_kind(&self, name: &str) -> Option<&RecordFieldType> {
        let declared = self.storage_expected(name)?;
        Some(self.integer_producers.get(name).unwrap_or(declared))
    }

    pub(crate) fn for_write(&self, site: NodeId, name: &str) -> Option<&RecordFieldType> {
        let (tag, root) = self.writes.get(&site)?;
        let binding = self.rows.get(name)?;
        if tag != name || *root != binding.root { return None; }
        self.expected(name)
    }
}

/// `묶음` and a 차림 of them name no kind for their entries, and `있없` is not
/// the kind of the value that a selection returns. Such a value is saved the
/// way a 짝맞춤 is: each exact entry carries its own kind.
fn entries_without_kind(mut kind: &RecordFieldType) -> bool {
    loop {
        match kind {
            RecordFieldType::Named { name } => return name == "묶음",
            RecordFieldType::Applied { name, .. } if name == "있없" => return true,
            RecordFieldType::Applied { name, args } if name == "차림" && args.len() == 1 => kind = &args[0],
            _ => return false,
        }
    }
}

fn selection_root(mut expr: &Expr) -> Option<&Expr> {
    loop { match &expr.kind {
        ExprKind::Var(_) => return Some(expr),
        ExprKind::FieldAccess { target, .. } if matches!(&target.kind, ExprKind::Var(_)) => return Some(target),
        ExprKind::SelectionPlace { target, .. } => expr = target,
        ExprKind::MultiAxisSelection(selection) => expr = &selection.target,
        _ => return None,
    } }
}

fn root_name(expr: &Expr) -> Option<&str> {
    let ExprKind::Var(name) = &selection_root(expr)?.kind else { return None; };
    Some(name)
}

pub(crate) fn expression_type_from_owners(expr: &Expr, bindings: BTreeMap<String, RecordFieldType>, call_results: &BTreeMap<String, Option<RecordFieldType>>, epoch: ddonirang_lang::SourceEpoch) -> Option<RecordFieldType> {
    let bindings = bindings.into_iter().map(|(name, kind)| (name, Binding { root: 0, kind: Some(kind), equation:false })).collect();
    expression_type_inner(expr, &bindings, call_results, true, epoch)
}

fn expression_type(expr: &Expr, bindings: &BTreeMap<String, Binding>, call_results: &BTreeMap<String, Option<RecordFieldType>>) -> Option<RecordFieldType> {
    expression_type_inner(expr, bindings, call_results, false, ddonirang_lang::SourceEpoch::PreV25)
}

fn expression_type_inner(expr: &Expr, bindings: &BTreeMap<String, Binding>, call_results: &BTreeMap<String, Option<RecordFieldType>>, preserve_negated_owner: bool, epoch: ddonirang_lang::SourceEpoch) -> Option<RecordFieldType> {
    enum Job<'a> { Expr(&'a Expr), Tuple(usize), Infix(&'a str), Select(&'a [TensorAxisSelector]), Index(&'a Expr) }
    let mut pending = vec![Job::Expr(expr)];
    let mut built = Vec::<RecordFieldType>::new();
    while let Some(job) = pending.pop() {
        match job {
            Job::Expr(expr) => {
                if preserve_negated_owner {
                    if let Some(operand) = expr.source_negated_operand() {
                        pending.push(Job::Expr(operand));
                        continue;
                    }
                }
                match &expr.kind {
                ExprKind::Literal(Literal::Fixed64(_)) => {
                    // The parser owns spelling and default type. Equal raw
                    // values (1 and 1.0) do not issue the same child identity.
                    let TypeRef::Named(name) = expr.numeric_literal_source.as_ref()?.default_type() else { return None; };
                    built.push(RecordFieldType::Named { name });
                }
                ExprKind::Literal(Literal::String(_)) => built.push(RecordFieldType::Named { name: "글".into() }),
                ExprKind::Literal(Literal::Bool(_)) => built.push(RecordFieldType::Named { name: "참거짓".into() }),
                ExprKind::Var(name) if matches!(name.as_str(), "참" | "거짓") && !bindings.contains_key(name) =>
                    built.push(RecordFieldType::Named { name: "참거짓".into() }),
                ExprKind::Var(name) => built.push(bindings.get(name)?.kind.clone()?),
                ExprKind::FieldAccess { target, field, .. } => {
                    let ExprKind::Var(name) = &target.kind else { return None; };
                    let RecordFieldType::Record { fields } = bindings.get(name)?.kind.as_ref()? else { return None; };
                    built.push(fields.get(field)?.clone());
                }
                ExprKind::Infix { left, op, right } if matches!(op.as_str(), "+" | "-" | "*" | "/") => {
                    pending.push(Job::Infix(op));
                    pending.push(Job::Expr(right)); pending.push(Job::Expr(left));
                }
                ExprKind::Call { func, .. } if !bindings.contains_key(func) => {
                    let kind=crate::numeric_constraint_plan::sealed_numeric_constructor_result(func)
                        .and_then(|kind|record_type_identity(&kind,&RecordSchemas::new()).ok())
                        .or_else(||call_results.get(func).cloned().flatten())?;
                    built.push(kind);
                }
                ExprKind::TupleConstructor { elements } => {
                    pending.push(Job::Tuple(elements.len()));
                    pending.extend(elements.iter().rev().map(Job::Expr));
                }
                ExprKind::MultiAxisSelection(selection) if selection.selectors.len() == 1 => {
                    pending.push(Job::Select(&selection.selectors));
                    pending.push(Job::Expr(&selection.target));
                }
                ExprKind::SelectionPlace { target, index } => {
                    pending.push(Job::Index(index)); pending.push(Job::Expr(target));
                }
                _ => return None,
                }
            }
            Job::Tuple(n) => {
                let items = built.split_off(built.len().checked_sub(n)?);
                built.push(RecordFieldType::Tuple { items });
            }
            Job::Infix(op) => {
                let right = built.pop()?; let left = built.pop()?;
                if let (RecordFieldType::Named{name:a},RecordFieldType::Named{name:b})=(&left,&right) {
                    if let Some(TypeRef::Named(name))=crate::numeric_constraint_plan::numeric_operation_result_type(&TypeRef::Named(a.clone()),&TypeRef::Named(b.clone()),op) {
                        built.push(RecordFieldType::Named{name});continue;
                    }
                }
                // Mixed literals / integer-to-approximate admission remain
                // pending. Do not prohibit existing execution or certify an
                // unresolved result for persistence with a guessed type.
                if left != right { return None; }
                let RecordFieldType::Named { name } = &left else { return None; };
                if !matches!(name.as_str(), "바른수" | "셈수" | "나눔수")
                    && !(op == "+" && name == "글") { return None; }
                built.push(left);
            }
            Job::Select(selectors) => {
                let mut kind = built.pop()?;
                let RecordFieldType::Tuple { items } = &mut kind else { return None; };
                match &selectors[0] {
                    TensorAxisSelector::Range { start, end } => {
                        let (start, end) = (usize::try_from(*start).ok()?, usize::try_from(*end).ok()?);
                        if start > end { return None; }
                        built.push(RecordFieldType::Tuple { items: items.get(start..end)?.to_vec() });
                    }
                    TensorAxisSelector::Index(index) => {
                        let position = crate::source_analysis::static_tuple_index(index, epoch)?;
                        built.push(items.get(position)?.clone());
                    }
                    TensorAxisSelector::Full => return None,
                }
            }
            Job::Index(index) => {
                let kind = built.pop()?;
                let RecordFieldType::Tuple { items } = &kind else { return None; };
                let position = crate::source_analysis::static_tuple_index(index, epoch)?;
                built.push(items.get(position)?.clone());
            }
        }
    }
    if built.len() != 1 { return None; }
    built.pop()
}

// The parser's compilation-local lexical facts distinguish a callable's
// own result place from an equally spelled world slot. Do not issue a saved
// resource owner for a result write, or borrow a result of another callable.
fn owned_result_place_uses(program: &CanonProgram) -> BTreeMap<(&str, usize, usize), HashSet<NodeId>> {
    use ddonirang_lang::name_resolution::{BindingState, DefinitionKind};
    let mut places = BTreeMap::<_, HashSet<_>>::new();
    if let Some(facts) = program.origin.name_resolution() {
        for usage in facts.uses() {
            let BindingState::Final(key) = usage.state() else { continue; };
            let Some(definition) = facts.definition(*key) else { continue; };
            if definition.kind() != DefinitionKind::ResultPlace { continue; }
            let Some(callable) = definition.owner_callable().and_then(|key| facts.definition(key)) else { continue; };
            if callable.kind() != DefinitionKind::Callable { continue; }
            let span = callable.syntax_span();
            places.entry((callable.name(), span.start, span.end)).or_default().insert(usage.node());
        }
    }
    places
}

enum Scan<'a> { Expr(&'a Expr), Stmt(&'a Stmt) }
// Numbers whose saved form needs a source descriptor, and the lists, records,
// and positional values that hold one at any depth.
fn block_value_kind(kind: &RecordFieldType) -> bool {
    use ddonirang_lang::stdlib::canonicalize_type_alias;
    let fraction = |name: &str| matches!(canonicalize_type_alias(name), "나눔수" | "정확수");
    match kind {
        RecordFieldType::Named { name } => fraction(name) || canonicalize_type_alias(name) == "바른수",
        _ => {
            let mut pending = vec![kind];
            let mut found = false;
            while let Some(kind) = pending.pop() {
                match kind {
                    RecordFieldType::Named { name } => found |= fraction(name),
                    RecordFieldType::Applied { name, args } if canonicalize_type_alias(name) == "차림" => pending.extend(args),
                    RecordFieldType::Applied { .. } => {}
                    RecordFieldType::Record { fields } => pending.extend(fields.iter().map(|(_, kind)| kind)),
                    RecordFieldType::Tuple { items } => pending.extend(items),
                    _ => return false,
                }
            }
            found
        }
    }
}

/// A kind with a 나눔수 in it. Such a value was never saved without its kind.
fn holds_fraction(kind: &RecordFieldType) -> bool {
    match kind {
        RecordFieldType::Named { name } => ddonirang_lang::stdlib::canonicalize_type_alias(name) == "나눔수",
        RecordFieldType::Applied { args, .. } => args.iter().any(holds_fraction),
        RecordFieldType::Record { fields } => fields.iter().any(|(_, kind)| holds_fraction(kind)),
        RecordFieldType::Tuple { items } => items.iter().any(holds_fraction),
        _ => false,
    }
}

// Traverse only control flow with no declarations or other sources of local
// shadowing. Any other body still takes the conservative rejection path for
// the entire write set.
pub(crate) fn block_supported(stmts: &[Stmt]) -> bool {
    let mut pending: Vec<_> = stmts.iter().collect();
    while let Some(stmt) = pending.pop() {
        match stmt {
            Stmt::ForEach { body, .. } | Stmt::While { body, .. } | Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } => pending.extend(body.stmts.iter()),
            Stmt::If { then_body, else_body, .. } => {
                pending.extend(then_body.stmts.iter());
                if let Some(body) = else_body { pending.extend(body.stmts.iter()); }
            }
            Stmt::Choose { branches, else_body, .. } => {
                pending.extend(else_body.stmts.iter());
                for branch in branches { pending.extend(branch.body.stmts.iter()); }
            }
            Stmt::SumMatch { arms, default_body, .. } => {
                for arm in arms { pending.extend(arm.body.stmts.iter()); }
                if let Some(body) = default_body { pending.extend(body.stmts.iter()); }
            }
            Stmt::Try { body, .. } => pending.extend(body.stmts.iter()),
            Stmt::Contract { then_body, else_body, .. } => {
                pending.extend(else_body.stmts.iter());
                if let Some(body) = then_body { pending.extend(body.stmts.iter()); }
            }
            Stmt::Mutate { .. } | Stmt::Show { .. } | Stmt::Inspect { .. } | Stmt::Expr { .. } | Stmt::Send { .. }
            | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {},
            // A drawing block writes only the draw list, never a world name.
            Stmt::MetaBlock { .. } => {},
            _ => return false,
        }
    }
    true
}
// The same control flow, with outputs and new local names. The names come back
// so that no write to one is taken for a world write. A name the world also
// owns keeps the whole block on the conservative path.
fn block_locals<'a>(stmts: &'a [Stmt], bindings: &BTreeMap<String, Binding>, world_decls: &HashSet<String>) -> Option<Vec<&'a str>> {
    let mut locals = Vec::new();
    let mut pending: Vec<_> = stmts.iter().map(|stmt| (stmt, false)).collect();
    while let Some((stmt, inner)) = pending.pop() {
        match stmt {
            Stmt::ForEach { body, .. } | Stmt::While { body, .. } | Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } => pending.extend(body.stmts.iter().map(|stmt| (stmt, true))),
            Stmt::If { then_body, else_body, .. } => {
                pending.extend(then_body.stmts.iter().map(|stmt| (stmt, true)));
                if let Some(body) = else_body { pending.extend(body.stmts.iter().map(|stmt| (stmt, true))); }
            }
            Stmt::Choose { branches, else_body, .. } => {
                pending.extend(else_body.stmts.iter().map(|stmt| (stmt, true)));
                for branch in branches { pending.extend(branch.body.stmts.iter().map(|stmt| (stmt, true))); }
            }
            Stmt::SumMatch { arms, default_body, .. } => {
                for arm in arms { pending.extend(arm.body.stmts.iter().map(|stmt| (stmt, true))); }
                if let Some(body) = default_body { pending.extend(body.stmts.iter().map(|stmt| (stmt, true))); }
            }
            Stmt::Try { body, .. } => pending.extend(body.stmts.iter().map(|stmt| (stmt, true))),
            Stmt::Contract { then_body, else_body, .. } => {
                pending.extend(else_body.stmts.iter().map(|stmt| (stmt, true)));
                if let Some(body) = then_body { pending.extend(body.stmts.iter().map(|stmt| (stmt, true))); }
            }
            // It hides the world name inside its block. The numeric plan marks
            // each write that reaches it.
            Stmt::Definition { name, reaction: None, .. } if (bindings.contains_key(name) || world_decls.contains(name))
                && (inner || !writes_root(stmts, name)) => {},
            Stmt::Definition { name, reaction: None, .. } if !bindings.contains_key(name) && !world_decls.contains(name) =>
                locals.push(name.as_str()),
            Stmt::PublicObservation { .. } => {},
            _ if block_supported(std::slice::from_ref(stmt)) => {},
            _ => return None,
        }
    }
    Some(locals)
}
/// Whether any statement here, at any depth, writes to this name.
fn writes_root(stmts: &[Stmt], name: &str) -> bool {
    let mut written = BTreeSet::new();
    for stmt in stmts { reject_statement_writes(stmt, &mut written); }
    written.contains(name) || written.contains("*")
}
fn reject_nested_writes(expr: &Expr, rejected: &mut BTreeSet<String>) { reject_writes(Scan::Expr(expr), rejected, &HashSet::new()); }
pub(crate) fn reject_statement_writes(stmt: &Stmt, rejected: &mut BTreeSet<String>) { reject_writes(Scan::Stmt(stmt), rejected, &HashSet::new()); }
fn reject_writes(root: Scan<'_>, rejected: &mut BTreeSet<String>, local_results: &HashSet<NodeId>) {
    let mut pending = vec![root];
    while let Some(job) = pending.pop() {
        let stmt = match job {
            Scan::Expr(expr) => {
                match &expr.kind {
                    ExprKind::FunctionBlock{statements,result}=>{pending.push(Scan::Expr(result));pending.extend(statements.stmts.iter().map(Scan::Stmt));},
                    ExprKind::Thunk(body) => pending.extend(body.stmts.iter().map(Scan::Stmt)),
                    ExprKind::TupleConstructor { elements } | ExprKind::CollectionConstructor { elements } | ExprKind::Pipe { stages: elements } => pending.extend(elements.iter().map(Scan::Expr)),
                    ExprKind::Call { args, .. } | ExprKind::ProductConstruction { fields: args, .. } => pending.extend(args.iter().map(|arg| Scan::Expr(&arg.expr))),
                    // A branch value writes nothing; only what it carries is looked at.
                    ExprKind::SumBranchValue { payload, .. } => pending.extend(payload.iter().map(|argument| Scan::Expr(&argument.value))),
                    ExprKind::Choice { condition, then_value, else_value } => { pending.push(Scan::Expr(condition)); pending.push(Scan::Expr(then_value)); pending.push(Scan::Expr(else_value)); }
                    ExprKind::Infix { left, right, .. } => { pending.push(Scan::Expr(left)); pending.push(Scan::Expr(right)); }
                    ExprKind::Eval { thunk, .. } | ExprKind::Suffix { value: thunk, .. } | ExprKind::Nuance { expr: thunk, .. } | ExprKind::SeedLiteral { body: thunk, .. } => pending.push(Scan::Expr(thunk)),
                    ExprKind::MultiAxisSelection(selection) => pending.extend(selection.children().map(Scan::Expr)),
                    ExprKind::SelectionPlace { target, index } => { pending.push(Scan::Expr(target)); pending.push(Scan::Expr(index)); }
                    ExprKind::FieldAccess { target, .. } => pending.push(Scan::Expr(target)),
                    ExprKind::Pack { fields } => pending.extend(fields.iter().map(|(_, expr)| Scan::Expr(expr))),
                    ExprKind::Tensor(provider) => pending.push(Scan::Expr(provider.input())),
                    ExprKind::TemplateRender { inject, .. } | ExprKind::FormulaEval { inject, .. } => pending.extend(inject.iter().map(|(_, expr)| Scan::Expr(expr))),
                    ExprKind::Template(_) | ExprKind::Formula(_) => {},
                    ExprKind::Literal(_) | ExprKind::Var(_) | ExprKind::FlowValue => {},
                    // Unmapped executable expressions cannot certify that
                    // another resource's Tuple write set is complete.
                    _ => { rejected.insert("*".into()); },
                }
                continue;
            }
            Scan::Stmt(stmt) => stmt,
        };
        match stmt {
            Stmt::Mutate { target, value, deferred, .. } => {
                if *deferred || !local_results.contains(&target.id) {
                    if let Some(name) = root_name(target) { rejected.insert(name.to_owned()); }
                }
                pending.push(Scan::Expr(value));
            }
            Stmt::ResultFlow { destination, producer, .. } => {
                if !matches!(destination.kind, ExprKind::Var(_)) || !local_results.contains(&destination.id) {
                    if let Some(name) = root_name(destination) { rejected.insert(name.to_owned()); }
                }
                pending.push(Scan::Expr(producer));
            }
            Stmt::If { condition, then_body, else_body, .. } => {
                pending.push(Scan::Expr(condition));
                pending.extend(then_body.stmts.iter().map(Scan::Stmt));
                if let Some(body) = else_body { pending.extend(body.stmts.iter().map(Scan::Stmt)); }
            }
            Stmt::Repeat { body, .. } | Stmt::While { body, .. } | Stmt::ForEach { body, .. }
            | Stmt::Quantifier { body, .. } | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } | Stmt::Hook { body, .. }
            | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. } | Stmt::Guard { body, .. }
            | Stmt::Try { body, .. } | Stmt::Receive { body, .. } => pending.extend(body.stmts.iter().map(Scan::Stmt)),
            Stmt::Choose { branches, else_body, .. } => {
                pending.extend(else_body.stmts.iter().map(Scan::Stmt));
                for branch in branches { pending.extend(branch.body.stmts.iter().map(Scan::Stmt)); }
            }
            Stmt::SumMatch { subject, arms, default_body, .. } => {
                pending.push(Scan::Expr(subject));
                for arm in arms { pending.extend(arm.body.stmts.iter().map(Scan::Stmt)); }
                if let Some(body) = default_body { pending.extend(body.stmts.iter().map(Scan::Stmt)); }
            }
            Stmt::Contract { then_body, else_body, .. } => {
                pending.extend(else_body.stmts.iter().map(Scan::Stmt));
                if let Some(body) = then_body { pending.extend(body.stmts.iter().map(Scan::Stmt)); }
            }
            Stmt::Definition { value, .. } | Stmt::DerivedBinding {value,..} | Stmt::Expr { expr: value, .. }
            | Stmt::Show { expr: value, .. } | Stmt::Inspect { expr: value, .. }
            | Stmt::Return { value, .. } => pending.push(Scan::Expr(value)),
            Stmt::DeclBlock { items, .. } => for item in items {
                if let Some(value) = &item.value {
                    rejected.insert(item.name.clone());
                    pending.push(Scan::Expr(value));
                }
            },
            Stmt::PublicObservation { fields, .. } => pending.extend(fields.iter().map(|field| Scan::Expr(&field.value))),
            // Sending an alert writes no world name. Each receiving body is
            // scanned where it is defined.
            Stmt::Send { sender, payload, receiver, .. } => {
                pending.extend(sender.iter().map(Scan::Expr));
                pending.push(Scan::Expr(payload)); pending.push(Scan::Expr(receiver));
            }
            Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } | Stmt::Pragma { .. } | Stmt::MetaBlock { .. }
            | Stmt::SumDefinition { .. } => {},
            _ => { rejected.insert("*".into()); },
        }
    }
}
