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
}

impl TupleSavedTypePlan {
    pub(crate) fn compile(program: &CanonProgram, entry: Option<&str>, entry_first: bool, world_decls: &HashSet<String>, records: &RecordSchemas,
        numeric: Option<&crate::numeric_constraint_plan::NumericConstraintPlan>,nominals:&BTreeMap<String,(u8,[u8;32])>) -> Self {
        let mut result = Self::default();
        let mut bindings = BTreeMap::<String, Binding>::new();
        // One admitted numeric producer feeds execution and persistence. A
        // missing position owner is not re-inferred from spelling or a value.
        let expression_type = |expr: &Expr, bindings: &BTreeMap<String, Binding>, calls: &BTreeMap<String, Option<RecordFieldType>>| {
            let kind=if let Some(plan) = numeric { plan.position_types.get(&expr.id).cloned() }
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
        for stmt in statements {
            match stmt {
                Stmt::DeclBlock { items, .. } => for item in items {
                    let kind = if matches!(item.type_ref, TypeRef::Infer) {
                        item.value.as_ref().and_then(|expr| expression_type(expr, &bindings, &call_results))
                    } else { record_type_identity(&item.type_ref, records).ok().map(|kind|resolve_nominal_type(&kind,nominals)) };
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
                        bindings.insert(name.to_owned(), Binding { root: *id, kind: expression.clone(), equation });
                    }
                    let binding = &bindings[name];
                    // A replacement preserves the root descriptor only when
                    // the selected positions have exactly the RHS descriptor.
                    let expected = expression_type(target, &bindings, &call_results);
                    let whole_value = matches!(target.kind, ExprKind::Var(_)) && !*deferred && keep_on_failure.is_none();
                    let same_broad_producer = whole_value && result.matches_integer_producer(name, binding, value, numeric);
                    if binding.equation!=equation || (equation && !matches!(target.kind,ExprKind::Var(_)))
                        || (!equation && (expression.is_none() || expected!=expression)) {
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
                Stmt::ForEach { item, iterable, body, .. }
                    if numeric.is_some() && foreach_body_supported(body) => {
                    result.record_foreach_writes(item, iterable, body, &bindings, &mut Vec::new(),
                        world_decls, numeric.unwrap(), nominals);
                }
                Stmt::If { .. } if numeric.is_some() => {
                    if let Some(nodes) = conditional_nodes(stmt) {
                        result.record_conditional_writes(nodes, &bindings, numeric.unwrap());
                    } else {
                        reject_statement_writes(stmt, &mut result.rejected);
                    }
                }
                Stmt::Hook {kind:ddonirang_lang::HookKind::EveryMadi,body,..}
                    if numeric.is_some() && body.stmts.iter().all(|stmt| match stmt {
                        Stmt::Mutate { .. } | Stmt::Show { .. } | Stmt::Inspect { .. } => true,
                        Stmt::If { .. } => conditional_nodes(stmt).is_some(),
                        Stmt::Definition { name, type_ref: TypeRef::Named(kind), value, reaction: None, .. } =>
                            matches!(ddonirang_lang::stdlib::canonicalize_type_alias(kind), "바른수" | "나눔수")
                                && matches!(value.kind, ExprKind::Literal(_) | ExprKind::Var(_))
                                && !bindings.contains_key(name)
                                && !world_decls.contains(name),
                        _ => false,
                    }) => {
                    // A scalar local binding from a literal or reference cannot
                    // alias or write the root. The numeric plan still has to
                    // prove both the assignment target and RHS at their sites.
                    for child in &body.stmts {
                        if let Stmt::If { .. } = child {
                            if let Some(nodes) = conditional_nodes(child) {
                                result.record_conditional_writes(nodes, &bindings, numeric.unwrap());
                                continue;
                            }
                        }
                        let mut supplied=false;
                        if let Stmt::Mutate{id,target,value,deferred:false,keep_on_failure,..}=child {
                            if let ExprKind::Var(name)=&target.kind {
                                let target_kind = expression_type(target, &bindings, &call_results);
                                let value_kind = expression_type(value, &bindings, &call_results);
                                if !bindings.contains_key(name) && !world_decls.contains(name)
                                    && numeric.is_some_and(|plan| plan.implicit_world_hook_bindings.contains(id))
                                    && target_kind == value_kind
                                    && matches!(&target_kind, Some(RecordFieldType::Named { name })
                                        if matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name), "바른수" | "나눔수"))
                                {
                                    // This first write introduces the world slot; the admitted
                                    // numeric producer proves it is neither a local nor a capture.
                                    let binding = Binding { root: *id, kind: target_kind.clone(), equation: false };
                                    bindings.insert(name.clone(), binding);
                                }
                                if let Some(binding)=bindings.get(name) {
                                    let exact_number=matches!(&binding.kind,Some(RecordFieldType::Named{name})
                                        if matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name),"바른수" | "나눔수"));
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
                        if !supplied {reject_statement_writes(child,&mut result.rejected);}
                    }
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
                for stmt in &body.stmts {
                    if !seed.is_relocated_top_level_setup(stmt) {
                        reject_writes(Scan::Stmt(stmt), &mut result.rejected, local_results);
                    }
                }
            }
        }
        result
    }

    // Each nested collection iteration has its own numeric binding scope.
    // Preserve the ancestor world owners, but do not issue a world owner for
    // any active iteration item or for a declaration in a different branch.
    fn record_foreach_writes<'a>(
        &mut self,
        item: &'a str,
        iterable: &Expr,
        body: &'a ddonirang_lang::ast::Body,
        bindings: &BTreeMap<String, Binding>,
        active_items: &mut Vec<&'a str>,
        world_decls: &HashSet<String>,
        numeric: &crate::numeric_constraint_plan::NumericConstraintPlan,
        nominals: &BTreeMap<String, (u8, [u8; 32])>,
    ) {
        let mut loop_bindings = bindings.clone();
        loop_bindings.remove(item);
        active_items.push(item);
        reject_nested_writes(iterable, &mut self.rejected);
        for child in &body.stmts {
            if let Stmt::ForEach { item, iterable, body, .. } = child {
                self.record_foreach_writes(item, iterable, body, &loop_bindings,
                    active_items, world_decls, numeric, nominals);
                continue;
            }
            if let Stmt::If { .. } = child {
                if let Some(nodes) = conditional_nodes(child) {
                    self.record_conditional_writes(nodes, &loop_bindings, numeric);
                    continue;
                }
            }
            if let Stmt::Mutate { id, target, value, deferred: false, keep_on_failure: None, .. } = child {
                if let ExprKind::Var(name) = &target.kind {
                    if !active_items.contains(&name.as_str()) {
                        if let Some(binding) = loop_bindings.get(name) {
                            if self.matches_integer_producer(name, binding, value, Some(numeric)) {
                                self.runtime_rejected.insert(name.clone());
                                self.write_whole_value(*id, name, binding, value, Some(numeric));
                                reject_nested_writes(value, &mut self.rejected);
                                continue;
                            }
                        }
                    }
                    let kind = numeric.position_types.get(&target.id);
                    let exact_number = matches!(kind, Some(RecordFieldType::Named { name })
                        if matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name), "바른수" | "나눔수"));
                    if !active_items.contains(&name.as_str()) && exact_number
                        && kind.is_some_and(|kind| resolve_nominal_type(kind, nominals) == *kind)
                        && kind == numeric.position_types.get(&value.id) {
                        let owner = crate::numeric_constraint_plan::BindingOwner { scope: body.id, declaration: *id };
                        let new_root = !loop_bindings.contains_key(name) && !world_decls.contains(name)
                            && numeric.bindings.get(&owner).is_some_and(|ty| matches!(ty,
                                TypeRef::Named(name) if matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name), "바른수" | "나눔수")));
                        if new_root {
                            let binding = Binding { root: *id, kind: kind.cloned(), equation: false };
                            self.write(*id, name, &binding);
                            loop_bindings.insert(name.clone(), binding);
                            reject_nested_writes(value, &mut self.rejected);
                            continue;
                        }
                        if let Some(binding) = loop_bindings.get(name) {
                            if !binding.equation && binding.kind.as_ref() == kind
                                && self.rows.get(name).is_some_and(|row| row.root == binding.root) {
                                self.write(*id, name, binding);
                                reject_nested_writes(value, &mut self.rejected);
                                continue;
                            }
                        }
                    }
                }
            }
            reject_statement_writes(child, &mut self.rejected);
        }
        active_items.pop();
    }

    // A conditional may update an already-issued exact-number world slot or a
    // position of a typed tuple. It cannot issue a new root, use a local
    // shadow, or infer a type from the runtime value.
    fn record_conditional_writes(
        &mut self,
        nodes: Vec<Scan<'_>>,
        bindings: &BTreeMap<String, Binding>,
        numeric: &crate::numeric_constraint_plan::NumericConstraintPlan,
    ) {
        for node in nodes {
            let stmt = match node {
                Scan::Expr(expr) => {
                    reject_nested_writes(expr, &mut self.rejected);
                    continue;
                }
                Scan::Stmt(stmt) => stmt,
            };
            if let Stmt::Mutate { id, target, value, deferred: false, keep_on_failure: None, .. } = stmt {
                if let Some(root) = selection_root(target) {
                    let ExprKind::Var(name) = &root.kind else { unreachable!("selection root is a variable") };
                    if let Some(binding) = bindings.get(name) {
                        if root.id == target.id && self.matches_integer_producer(name, binding, value, Some(numeric)) {
                            self.runtime_rejected.insert(name.clone());
                            self.write_whole_value(*id, name, binding, value, Some(numeric));
                            reject_nested_writes(value, &mut self.rejected);
                            continue;
                        }
                        let expected = numeric.position_types.get(&target.id);
                        let exact_number = root.id == target.id
                            && matches!(&binding.kind, Some(RecordFieldType::Named { name })
                                if matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name), "바른수" | "나눔수"));
                        let tuple_selection = root.id != target.id
                            && matches!(&binding.kind, Some(RecordFieldType::Tuple { .. }));
                        if (exact_number || tuple_selection) && !binding.equation
                            && self.rows.get(name).is_some_and(|row| row.root == binding.root)
                            && numeric.position_types.get(&root.id) == binding.kind.as_ref()
                            && expected.is_some()
                            && expected == numeric.position_types.get(&value.id)
                        {
                            self.write(*id, name, binding);
                            reject_nested_writes(target, &mut self.rejected);
                            reject_nested_writes(value, &mut self.rejected);
                            continue;
                        }
                    }
                }
            }
            reject_statement_writes(stmt, &mut self.rejected);
        }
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
        } else { plan.position_types.get(&value.id)?.clone() };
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
        self.storage_expected(name)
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

fn selection_root(mut expr: &Expr) -> Option<&Expr> {
    loop { match &expr.kind {
        ExprKind::Var(_) => return Some(expr),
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
// Traverse only control flow with no declarations or other sources of local
// shadowing. Both branches must prove the same admitted root-write contract.
fn conditional_nodes(stmt: &Stmt) -> Option<Vec<Scan<'_>>> {
    let mut pending = vec![stmt];
    let mut nodes = Vec::new();
    while let Some(stmt) = pending.pop() {
        match stmt {
            Stmt::If { condition, then_body, else_body, .. } => {
                nodes.push(Scan::Expr(condition));
                if let Some(body) = else_body {
                    pending.extend(body.stmts.iter().rev());
                }
                pending.extend(then_body.stmts.iter().rev());
            }
            Stmt::Mutate { .. } | Stmt::Show { .. } | Stmt::Inspect { .. } => {
                nodes.push(Scan::Stmt(stmt));
            }
            _ => return None,
        }
    }
    Some(nodes)
}
// This only extends the former direct loop whitelist to nested iterations
// and the existing declaration-free conditional contract. Any other body
// still takes the conservative rejection path for the entire write set.
fn foreach_body_supported(body: &ddonirang_lang::ast::Body) -> bool {
    let mut pending: Vec<_> = body.stmts.iter().collect();
    while let Some(stmt) = pending.pop() {
        match stmt {
            Stmt::ForEach { body, .. } => pending.extend(body.stmts.iter()),
            Stmt::If { .. } if conditional_nodes(stmt).is_some() => {},
            Stmt::Mutate { .. } | Stmt::Show { .. } | Stmt::Inspect { .. } | Stmt::Expr { .. } => {},
            _ => return false,
        }
    }
    true
}
fn reject_nested_writes(expr: &Expr, rejected: &mut BTreeSet<String>) { reject_writes(Scan::Expr(expr), rejected, &HashSet::new()); }
fn reject_statement_writes(stmt: &Stmt, rejected: &mut BTreeSet<String>) { reject_writes(Scan::Stmt(stmt), rejected, &HashSet::new()); }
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
                if *deferred || !matches!(target.kind, ExprKind::Var(_)) || !local_results.contains(&target.id) {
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
            Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } | Stmt::Pragma { .. } | Stmt::MetaBlock { .. } => {},
            _ => { rejected.insert("*".into()); },
        }
    }
}
