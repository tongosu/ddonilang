//! Evaluation context, metering, diagnostics and rollback; implementations moved unchanged.
use super::*;


use crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1 as SliceFailure;
use crate::unit_wire::resumable_complete_state::{
    check_paused_locals_positions, encode_paused_locals_with_positions, FrameIntegerPositions, FrameLocalValues,
};
use super::value_bridge::{restore_paused_runtime_value_with_source, save_paused_runtime_value};
use super::paused_view::PausedViewSource;

pub(super) fn encode_scope_type(kind: &TypeRef) -> Result<ResourceValue, SliceFailure> {
    enum Job<'a> { Type(&'a TypeRef), End(Vec<ResourceValue>, usize) }
    let marker = |name: &str| ResourceValue::String(name.into());
    let mut pending = vec![Job::Type(kind)];
    let mut output = Vec::new();
    while let Some(job) = pending.pop() {
        let (header, children) = match job {
            Job::Type(TypeRef::Named(name)) => (vec![marker("named"), marker(name)], &[][..]),
            Job::Type(TypeRef::Infer) => (vec![marker("infer")], &[][..]),
            Job::Type(TypeRef::Applied { name, args }) => (vec![marker("applied"), marker(name)], args.as_slice()),
            Job::Type(TypeRef::Tuple(items)) => (vec![marker("tuple")], items.as_slice()),
            Job::Type(TypeRef::Function { params, result }) => {
                pending.push(Job::End(vec![marker("function")], params.len() + 1));
                pending.push(Job::Type(result));
                pending.extend(params.iter().rev().map(Job::Type));
                continue;
            }
            Job::Type(TypeRef::Tensor { element, shape }) => {
                let shape = ResourceValue::List(shape.iter().map(|axis| slice_index(*axis)).collect());
                pending.push(Job::End(vec![marker("tensor"), shape], 1));
                pending.push(Job::Type(element));
                continue;
            }
            Job::Type(_) => return Err(SliceFailure::UnsupportedDurability),
            Job::End(mut header, count) => {
                let children = output.split_off(output.len() - count);
                header.extend(children);
                output.push(ResourceValue::List(header));
                continue;
            }
        };
        pending.push(Job::End(header, children.len()));
        pending.extend(children.iter().rev().map(Job::Type));
    }
    output.pop().ok_or(SliceFailure::InvalidInput)
}

pub(super) fn decode_scope_type(saved: &ResourceValue) -> Result<TypeRef, SliceFailure> {
    enum Job<'a> {
        Type(&'a ResourceValue), Applied(String, usize), Tuple(usize), Function(usize), Tensor(Vec<u64>),
    }
    let mut pending = vec![Job::Type(saved)];
    let mut output = Vec::new();
    while let Some(job) = pending.pop() {
        match job {
            Job::Type(ResourceValue::List(fields)) => {
                let [ResourceValue::String(kind), fields @ ..] = fields.as_slice() else {
                    return Err(SliceFailure::InvalidInput);
                };
                match (kind.as_str(), fields) {
                    ("named", [ResourceValue::String(name)]) => output.push(TypeRef::Named(name.clone())),
                    ("infer", []) => output.push(TypeRef::Infer),
                    ("applied", [ResourceValue::String(name), args @ ..]) => {
                        pending.push(Job::Applied(name.clone(), args.len()));
                        pending.extend(args.iter().rev().map(Job::Type));
                    }
                    ("tuple", args) => {
                        pending.push(Job::Tuple(args.len()));
                        pending.extend(args.iter().rev().map(Job::Type));
                    }
                    ("function", [params @ .., result]) => {
                        pending.push(Job::Function(params.len()));
                        pending.push(Job::Type(result));
                        pending.extend(params.iter().rev().map(Job::Type));
                    }
                    ("tensor", [ResourceValue::List(shape), element]) => {
                        let shape = shape.iter().map(read_slice_index).collect::<Result<Vec<_>, _>>()?;
                        pending.push(Job::Tensor(shape));
                        pending.push(Job::Type(element));
                    }
                    _ => return Err(SliceFailure::InvalidInput),
                }
            }
            Job::Type(_) => return Err(SliceFailure::InvalidInput),
            Job::Applied(name, len) => {
                let args = output.split_off(output.len() - len);
                output.push(TypeRef::Applied { name, args });
            }
            Job::Tuple(len) => {
                let args = output.split_off(output.len() - len);
                output.push(TypeRef::Tuple(args));
            }
            Job::Function(len) => {
                let result = Box::new(output.pop().ok_or(SliceFailure::InvalidInput)?);
                let params = output.split_off(output.len() - len);
                output.push(TypeRef::Function { params, result });
            }
            Job::Tensor(shape) => {
                let element = Box::new(output.pop().ok_or(SliceFailure::InvalidInput)?);
                output.push(TypeRef::Tensor { element, shape });
            }
        }
    }
    output.pop().ok_or(SliceFailure::InvalidInput)
}

/// The number a key means when its stored text can take more than one form.
fn exact_key_number(value: &Value) -> Option<BigRational> {
    match value {
        Value::Fixed64(value) if value.frac_part() == 0 => Some(BigRational::from_integer(BigInt::from(value.int_part()))),
        Value::Integer(value) => Some(value.ratio().clone()),
        Value::Rational(value) => Some(value.ratio().clone()),
        Value::ExactNumber(value) if value.dim().is_dimensionless() => value.number().to_rational().ok(),
        _ => None,
    }
}

/// Whether `value` is a collection with such a number somewhere inside.
fn holds_key_number(value: &Value) -> bool {
    let mut pending = vec![(value, false)];
    while let Some((value, inside)) = pending.pop() {
        match value {
            Value::List(items) | Value::Tuple(items) => pending.extend(items.iter().map(|item| (item, true))),
            Value::Set(items) | Value::Pack(items) | Value::Record { fields: items, .. } => pending.extend(items.values().map(|item| (item, true))),
            Value::Map(entries) => pending.extend(entries.values().flat_map(|entry| [(&entry.key, true), (&entry.value, true)])),
            Value::SumBranch { payload, .. } => pending.extend(payload.iter().map(|(_, item)| (item, true))),
            Value::Fixed64(_) | Value::Integer(_) | Value::Rational(_) | Value::ExactNumber(_) if inside => return true,
            _ => {}
        }
    }
    false
}

/// The collection keys of one 짝맞춤 or 모음, grouped so that building it does
/// not compare every pair of keys. A group only narrows the search.
#[derive(Default)]
pub(super) struct NumberKeyIndex(Option<BTreeMap<u64, Vec<String>>>);

/// Equal for any two keys `same_collection_key` accepts, and the number of
/// values visited. The items of a 모음 or 짝맞춤 count without their order.
fn number_key_group(value: &Value, text: fn(&Value) -> String) -> (u64, usize) {
    use std::hash::{Hash, Hasher};
    fn mix(path: u64, part: impl Hash) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut hasher);
        part.hash(&mut hasher);
        hasher.finish()
    }
    let (mut group, mut visits) = (0u64, 0usize);
    let mut pending = vec![(value, 0u64)];
    while let Some((value, path)) = pending.pop() {
        visits += 1;
        match value {
            Value::List(items) | Value::Tuple(items) => {
                group = group.wrapping_add(mix(path, items.len() as u64));
                pending.extend(items.iter().enumerate().map(|(index, item)| (item, mix(path, index as u64))));
            }
            Value::Pack(items) | Value::Record { fields: items, .. } =>
                pending.extend(items.iter().map(|(name, item)| (item, mix(path, name)))),
            Value::SumBranch { branch, payload, .. } => {
                group = group.wrapping_add(mix(path, branch));
                pending.extend(payload.iter().map(|(_, item)| (item, mix(path, 0u64))));
            }
            Value::Set(items) => {
                group = group.wrapping_add(mix(path, items.len() as u64));
                pending.extend(items.values().map(|item| (item, mix(path, 0u64))));
            }
            Value::Map(entries) => {
                group = group.wrapping_add(mix(path, entries.len() as u64));
                pending.extend(entries.values().flat_map(|entry| [(&entry.key, mix(path, 0u64)), (&entry.value, mix(path, 1u64))]));
            }
            _ => group = group.wrapping_add(match exact_key_number(value) {
                Some(number) => mix(path, number),
                None => mix(path, text(value)),
            }),
        }
    }
    (group, visits)
}

fn slice_index(value: u64) -> ResourceValue {
    ResourceValue::Bytes(ddonirang_core::bytes::ByteSequence::new(value.to_be_bytes().to_vec()))
}

fn read_slice_index(value: &ResourceValue) -> Result<u64, SliceFailure> {
    let ResourceValue::Bytes(value) = value else { return Err(SliceFailure::InvalidInput); };
    Ok(u64::from_be_bytes(value.as_slice().try_into().map_err(|_| SliceFailure::InvalidInput)?))
}

fn sorted_scope_rows(rows: FrameLocalValues) -> ResourceValue {
    ResourceValue::List(rows.into_iter().map(|(name, value)| {
        ResourceValue::List(vec![ResourceValue::String(name), value])
    }).collect())
}

fn read_scope_rows<T>(
    rows: &ResourceValue, mut convert: impl FnMut(&ResourceValue) -> Result<T, SliceFailure>,
) -> Result<HashMap<String, T>, SliceFailure> {
    let ResourceValue::List(rows) = rows else { return Err(SliceFailure::InvalidInput); };
    let mut previous: Option<&str> = None;
    let mut result = HashMap::new();
    for row in rows {
        let ResourceValue::List(fields) = row else { return Err(SliceFailure::InvalidInput); };
        let [ResourceValue::String(name), value] = fields.as_slice() else { return Err(SliceFailure::InvalidInput); };
        if name.is_empty() || previous.is_some_and(|key| key >= name.as_str()) {
            return Err(SliceFailure::InvalidInput);
        }
        previous = Some(name);
        result.insert(name.clone(), convert(value)?);
    }
    Ok(result)
}


pub(super) fn encode_binding_type_scope(scope: &BindingTypeScope) -> Result<ResourceValue, SliceFailure> {
    let rows = scope.iter().map(|(name, (kind, optional))| {
        let mut fields = vec![encode_scope_type(kind)?, ResourceValue::Bool(*optional)];
        if let Some(producer) = scope.producer(name) {
            let encoded = match producer {
                StorageProducer::Source(node) => slice_index(*node),
                _ => ResourceValue::List(vec![ResourceValue::String("projection".into()),
                    ResourceValue::Bytes(ddonirang_core::bytes::ByteSequence::new(
                        serde_json::to_vec(producer).map_err(|_| SliceFailure::InvalidInput)?))]),
            };
            fields.push(encoded);
        }
        Ok((name.clone(), ResourceValue::List(fields)))
    }).collect::<Result<FrameLocalValues, SliceFailure>>()?;
    Ok(sorted_scope_rows(rows))
}

pub(super) fn decode_binding_type_scope(saved: &ResourceValue) -> Result<BindingTypeScope, SliceFailure> {
    let rows = read_scope_rows(saved, |value| {
        let ResourceValue::List(fields) = value else { return Err(SliceFailure::InvalidInput); };
        let (kind, optional, producer) = match fields.as_slice() {
            [kind, ResourceValue::Bool(optional)] => (kind, *optional, None),
            [kind, ResourceValue::Bool(optional), producer] => {
                let producer = match producer {
                    ResourceValue::Bytes(_) => StorageProducer::Source(read_slice_index(producer)?),
                    ResourceValue::List(fields) => {
                        let [ResourceValue::String(tag), ResourceValue::Bytes(bytes)] = fields.as_slice()
                            else { return Err(SliceFailure::InvalidInput); };
                        if tag != "projection" { return Err(SliceFailure::InvalidInput); }
                        let producer: StorageProducer = serde_json::from_slice(bytes.as_slice())
                            .map_err(|_| SliceFailure::InvalidInput)?;
                        if matches!(producer, StorageProducer::Source(_)) { return Err(SliceFailure::CustodyConflict); }
                        producer
                    }
                    _ => return Err(SliceFailure::InvalidInput),
                };
                (kind, *optional, Some(producer))
            }
            _ => return Err(SliceFailure::InvalidInput),
        };
        let kind = decode_scope_type(kind)?;
        Ok(((kind, optional), producer))
    })?;
    let mut scope = BindingTypeScope::new();
    for (name, (declaration, producer)) in rows {
        scope.insert(name.clone(), declaration);
        scope.set_producer(&name, producer);
    }
    Ok(scope)
}

// The source producer is independent of the declared broad type. A proof
// is issued only from the checked expression plan or a prior owned binding.
pub(super) fn broad_storage_binding(program: &DdnProgram, kind: &TypeRef) -> bool {
    let mut pending = vec![kind];
    let mut seen = BTreeSet::new();
    while let Some(kind) = pending.pop() {
        match kind {
            TypeRef::Infer => return true,
            TypeRef::Named(name) if matches!(name.as_str(), "값" | "수" | "차림" | "모음" | "짝맞춤") => return true,
            TypeRef::Named(name) if seen.insert(name.as_str()) => {
                if let Some(fields) = program.record_schemas.get(name) {
                    pending.extend(fields.values());
                }
                if let Some(branches) = program.program.root_stmts.iter().rev().find_map(|statement| match statement {
                    ddonirang_lang::Stmt::SumDefinition { name: owner, branches, .. } if owner == name => Some(branches),
                    _ => None,
                }) {
                    pending.extend(branches.iter().flat_map(|branch| branch.payload.iter().map(|pin| &pin.type_ref)));
                }
            }
            TypeRef::Tuple(items) => pending.extend(items),
            TypeRef::Applied { name, args } if matches!(name.as_str(), "차림" | "모음" | "짝맞춤" | "맺음") =>
                pending.extend(args),
            _ => {}
        }
    }
    false
}

fn known_storage_producer(program: &DdnProgram, producer: NodeId) -> bool {
    use ddonirang_core::platform::RecordFieldType as R;
    use crate::numeric_constraint_plan::NumericKind;
    program.numeric_constraint_plan.as_ref().is_some_and(|plan| {
        plan.literals.get(&producer) == Some(&NumericKind::Integer)
            || plan.stored_type(&producer).is_some_and(|kind|
                !matches!(kind, R::Named { name } if matches!(name.as_str(), "값" | "수" | "차림" | "모음" | "짝맞춤")))
    })
}

fn storage_source_kind(program: &DdnProgram, producer: NodeId) -> Option<ddonirang_core::platform::RecordFieldType> {
    use ddonirang_core::platform::RecordFieldType as R;
    use crate::numeric_constraint_plan::NumericKind;
    if !known_storage_producer(program, producer) { return None; }
    let plan = program.numeric_constraint_plan.as_ref()?;
    if plan.literals.get(&producer) == Some(&NumericKind::Integer) {
        return Some(R::Named { name: "바른수".into() });
    }
    plan.stored_type(&producer).cloned()
}

fn storage_success_kind(program: &DdnProgram, source: NodeId) -> Option<ddonirang_core::platform::RecordFieldType> {
    let kind = program.numeric_constraint_plan.as_ref()?.expressions.get(&source)?;
    let TypeRef::Applied { name, args } = kind else { return None; };
    let (success, _) = ddonirang_lang::sum_owner::resolve_result_type_arguments(name, args).ok()?;
    if broad_storage_binding(program, success) { return None; }
    ddonirang_lang::runtime::record_type_identity(success, &program.record_schemas).ok()
}

enum StorageOwner<'a> {
    Proof(&'a StorageProducer),
    Source(NodeId),
    Unproved,
    SelectedIndex(&'a StorageProducer, usize),
    Selected(&'a StorageProducer, &'a StorageRead),
    EditedSequence { base: &'a StorageProducer, tuple: bool, length: usize, edits: &'a [StorageSequenceEdit], start: usize, end: usize },
    MappedSequence {
        call: NodeId,
        target: StorageFunctionTarget,
        children: &'a [Option<Arc<StorageProducer>>],
        start: usize,
        end: usize,
    },
    Sequence {
        sequence: NodeId,
        children: &'a [(usize, Arc<StorageProducer>)],
        start: usize,
        end: usize,
    },
}

fn storage_read_matches(source: &crate::numeric_constraint_plan::StorageReadSource, selector: &StorageRead) -> bool {
    storage_selector_matches(&source.selector, selector)
}

fn storage_selector_matches(expected: &crate::numeric_constraint_plan::StorageReadSelector, selector: &StorageRead) -> bool {
    use crate::numeric_constraint_plan::StorageReadSelector as S;
    match (expected, selector) {
        (S::Field(expected), StorageRead::Field(actual)) => expected == actual,
        (S::Index(expected, _), StorageRead::Index(actual)) => expected.is_none_or(|index| index == *actual),
        (S::Index(_, expected) | S::MapLookup { canonical: expected, .. }, StorageRead::MapKey(actual)) => expected.as_ref().is_none_or(|key| key == actual),
        (S::Range(expected), StorageRead::Range { start, end }) =>
            start <= end && expected.is_none_or(|bounds| bounds == (*start, *end)),
        _ => false,
    }
}

// Read proofs name the evaluated receiver and the actual selected member.
// Compose ranges without copying or re-evaluating previous operands.
fn resolve_storage_owner<'a>(
    plan: &crate::numeric_constraint_plan::NumericConstraintPlan,
    mut owner: StorageOwner<'a>,
) -> Option<StorageOwner<'a>> {
    use crate::numeric_constraint_plan::StorageFieldCarrier;
    enum Step<'a> { Selector(&'a StorageRead), Index(usize), Window(usize, usize) }
    let mut selectors = Vec::new();
    loop {
        owner = match owner {
            StorageOwner::SelectedIndex(target, index) => {
                selectors.push(Step::Index(index));
                owner = StorageOwner::Proof(target);
                continue;
            }
            StorageOwner::Selected(target, selector) => {
                selectors.push(Step::Selector(selector));
                owner = StorageOwner::Proof(target);
                continue;
            }
            StorageOwner::Proof(StorageProducer::WriteSelection { selector, target, .. }) => {
                selectors.push(Step::Selector(selector));
                owner = StorageOwner::Proof(target);
                continue;
            }
            StorageOwner::Proof(StorageProducer::EditedSequence { base, tuple, length, edits }) =>
                StorageOwner::EditedSequence { base, tuple: *tuple, length: *length, edits, start: 0, end: *length },
            StorageOwner::Proof(StorageProducer::Source(sequence)) if plan.sequence_sources.contains_key(sequence) => {
                let (_, sources) = plan.sequence_sources.get(sequence)?;
                StorageOwner::Sequence { sequence: *sequence, children: &[], start: 0, end: sources.len() }
            }
            StorageOwner::Source(sequence) if plan.sequence_sources.contains_key(&sequence) => {
                let (_, sources) = plan.sequence_sources.get(&sequence)?;
                StorageOwner::Sequence { sequence, children: &[], start: 0, end: sources.len() }
            }
            StorageOwner::Proof(StorageProducer::Result { value, .. } | StorageProducer::BlockResult { value, .. }) => {
                owner = StorageOwner::Proof(value);
                continue;
            }
            StorageOwner::Proof(StorageProducer::Read { selector, target, window, .. }) => {
                selectors.push(Step::Selector(selector));
                if let Some((start, end)) = window { selectors.push(Step::Window(*start, *end)); }
                owner = StorageOwner::Proof(target);
                continue;
            }
            StorageOwner::Proof(StorageProducer::MappedSequence { call, target, children }) =>
                StorageOwner::MappedSequence { call: *call, target: *target, children, start: 0, end: children.len() },
            StorageOwner::Proof(StorageProducer::Sequence { sequence, children }) => {
                let (_, sources) = plan.sequence_sources.get(sequence)?;
                StorageOwner::Sequence { sequence: *sequence, children, start: 0, end: sources.len() }
            }
            other => other,
        };
        let Some(step) = selectors.pop() else { return Some(owner); };
        let window_selector;
        let selector = match step {
            Step::Selector(selector) => selector,
            Step::Index(index) => { window_selector = StorageRead::Index(index); &window_selector }
            Step::Window(start, end) => { window_selector = StorageRead::Range { start, end }; &window_selector }
        };
        owner = match (owner, selector) {
            (StorageOwner::Proof(StorageProducer::Map { entries, .. }), StorageRead::MapKey(key)) => {
                let index = entries.binary_search_by(|entry| entry.canonical.cmp(key)).ok()?;
                entries[index].value.as_deref().map_or(StorageOwner::Unproved, StorageOwner::Proof)
            }
            (StorageOwner::Proof(StorageProducer::Map { entries, .. }), StorageRead::Field(name)) => {
                let key = map_key_canon(&Value::String(name.clone()));
                let index = entries.binary_search_by(|entry| entry.canonical.cmp(&key)).ok()?;
                entries[index].value.as_deref().map_or(StorageOwner::Unproved, StorageOwner::Proof)
            }
            (StorageOwner::Proof(StorageProducer::Fields { fields, children }), StorageRead::Field(name)) => {
                let sources = plan.field_sources.get(fields)?;
                if !matches!(sources.carrier, StorageFieldCarrier::Record { .. } | StorageFieldCarrier::Pack) {
                    return None;
                }
                let (source, _) = sources.fields.get(name)?;
                match children.binary_search_by(|(child, _)| child.cmp(name)) {
                    Ok(index) => StorageOwner::Proof(children[index].1.as_ref()),
                    Err(_) => StorageOwner::Source(*source),
                }
            }
            (StorageOwner::EditedSequence { base, edits, start, end, .. }, StorageRead::Index(index)) => {
                let index = start.checked_add(*index).filter(|index| *index < end)?;
                edited_sequence_member(base, edits, index)?
            }
            (StorageOwner::EditedSequence { base, tuple, length, edits, start, end }, StorageRead::Range { start: first, end: last }) => {
                let first = start.checked_add(*first)?;
                let last = start.checked_add(*last)?;
                if first > last || last > end { return None; }
                StorageOwner::EditedSequence { base, tuple, length, edits, start: first, end: last }
            }
            (StorageOwner::Proof(StorageProducer::MappedMember { index, length, value, .. }), StorageRead::Index(actual))
                if index == actual && index < length =>
                value.as_deref().map_or(StorageOwner::Unproved, StorageOwner::Proof),
            (StorageOwner::MappedSequence { children, start, end, .. }, StorageRead::Index(index)) => {
                let index = start.checked_add(*index).filter(|index| *index < end)?;
                children.get(index)?.as_deref().map_or(StorageOwner::Unproved, StorageOwner::Proof)
            }
            (StorageOwner::MappedSequence { call, target, children, start, end }, StorageRead::Range { start: first, end: last }) => {
                let first = start.checked_add(*first)?;
                let last = start.checked_add(*last)?;
                if first > last || last > end { return None; }
                StorageOwner::MappedSequence { call, target, children, start: first, end: last }
            }
            (StorageOwner::Sequence { sequence, children, start, end }, StorageRead::Index(index)) => {
                let index = start.checked_add(*index).filter(|index| *index < end)?;
                let (_, sources) = plan.sequence_sources.get(&sequence)?;
                match children.binary_search_by_key(&index, |(child, _)| *child) {
                    Ok(index) => StorageOwner::Proof(children[index].1.as_ref()),
                    Err(_) => StorageOwner::Source(sources.get(index)?.0),
                }
            }
            (StorageOwner::Sequence { sequence, children, start, end }, StorageRead::Range { start: first, end: last }) => {
                let first = start.checked_add(*first)?;
                let last = start.checked_add(*last)?;
                if first > last || last > end { return None; }
                StorageOwner::Sequence { sequence, children, start: first, end: last }
            }
            _ => return None,
        };
    }
}

fn edited_sequence_member<'a>(base: &'a StorageProducer, edits: &'a [StorageSequenceEdit], index: usize) -> Option<StorageOwner<'a>> {
    let slot = edits.partition_point(|edit| edit.end <= index);
    if let Some(edit) = edits.get(slot).filter(|edit| edit.start <= index) {
        return match edit.selector {
            StorageRead::Range { start, .. } => Some(StorageOwner::SelectedIndex(&edit.value, index.checked_sub(start)?)),
            _ => Some(StorageOwner::Proof(&edit.value)),
        };
    }
    Some(StorageOwner::SelectedIndex(base, index))
}

fn sequence_owner_shape(plan: &crate::numeric_constraint_plan::NumericConstraintPlan, owner: StorageOwner<'_>) -> Option<(bool, usize)> {
    match resolve_storage_owner(plan, owner)? {
        StorageOwner::Sequence { sequence, start, end, .. } => Some((plan.sequence_sources.get(&sequence)?.0, end - start)),
        StorageOwner::MappedSequence { start, end, .. } => Some((false, end - start)),
        StorageOwner::EditedSequence { tuple, start, end, .. } => Some((tuple, end - start)),
        _ => None,
    }
}

fn selection_bounds(selector: &StorageRead, length: usize) -> Option<(usize, usize)> {
    match selector {
        StorageRead::Index(index) if *index < length => Some((*index, index + 1)),
        StorageRead::Range { start, end } if start <= end && *end <= length => Some((*start, *end)),
        _ => None,
    }
}

fn contains_storage_write(producer: &StorageProducer, write: NodeId, depth: usize) -> bool {
    match producer {
        StorageProducer::EditedSequence { edits, .. } => edits.iter().any(|child| child.write == write && child.depth == depth),
        StorageProducer::Map { entries, .. } => entries.iter().any(|entry| entry.write == Some((write, depth))),
        _ => false,
    }
}

fn storage_result_call_matches(program: &DdnProgram, plan: &crate::numeric_constraint_plan::NumericConstraintPlan,
    call: NodeId, definition: NodeId) -> bool {
    if let Some(binding) = plan.source_calls.get(&call) {
        return binding.definition().id == definition;
    }
    // An overloaded source call has no single static winner. Only the actual
    // successful result owner, admitted by the original call's candidate set,
    // may prove a returned value. Do not pick an overload from its spelling.
    let origin = &program.program.origin;
    origin.authored_call_candidates.get(&call).is_some_and(|owners| owners.contains(&definition))
        && origin.registered_call_candidates.get(&call).is_none_or(|owners| owners.contains(&definition))
}

fn storage_function_map_valid(program: &DdnProgram, plan: &crate::numeric_constraint_plan::NumericConstraintPlan,
    call: NodeId, target: StorageFunctionTarget, children: &[Option<Arc<StorageProducer>>]) -> bool {
    let Some(expected) = plan.function_map_sources.get(&call) else { return false; };
    match target {
        StorageFunctionTarget::Anonymous(body) => {
            let Some(root) = plan.function_roots.get(&body) else { return false; };
            if &root.function_type != expected || plan.function_graphs.get(body).is_none() { return false; }
            let result = match &root.body.kind {
                ExprKind::FunctionBlock { result, .. } => result.as_ref(),
                _ => &root.body,
            };
            children.iter().flatten().all(|proof| matches!(result.kind, ExprKind::Var(_))
                || proof.source() == body || proof.source() == result.id)
        }
        StorageFunctionTarget::Named(definition) => {
            let Some(seed) = program.program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed)
                .find(|seed| seed.id == definition) else { return false; };
            if !ddonirang_lang::runtime::resolve_source_function_definition(&program.program, &seed.canonical_name, expected)
                .is_ok_and(|admitted| admitted.id == definition) { return false; }
            if seed.body.is_some() && plan.function_graphs.get(definition).is_none() { return false; }
            children.iter().flatten().all(|proof| matches!(proof.as_ref(),
                StorageProducer::Result { definition: owner, call: None, .. } if *owner == definition))
        }
    }
}

pub(super) fn storage_producer_valid(program: &DdnProgram, producer: &StorageProducer) -> bool {
    let Some(plan) = program.numeric_constraint_plan.as_ref() else { return false; };
    let mut pending = vec![producer];
    let mut validated = HashSet::new();
    while let Some(producer) = pending.pop() {
        // A split range can retain the same immutable replacement proof.
        // Check its node once, while validating each parent interval separately.
        if !validated.insert(producer as *const StorageProducer) { continue; }
        match producer {
            StorageProducer::Source(node) if known_storage_producer(program, *node) => {},
            StorageProducer::Success { success } if storage_success_kind(program, *success).is_some() => {},
            StorageProducer::Sequence { sequence, children } => {
                let Some((_, sources)) = plan.sequence_sources.get(sequence) else { return false; };
                let mut previous = None;
                for (index, child) in children {
                    let Some((source, is_variable)) = sources.get(*index) else { return false; };
                    if previous.is_some_and(|prior| prior >= *index)
                        || (!*is_variable && child.source() != *source) { return false; }
                    previous = Some(*index);
                    pending.push(child.as_ref());
                }
            }
            StorageProducer::MappedSequence { call, target, children } => {
                if !storage_function_map_valid(program, plan, *call, *target, children) { return false; }
                pending.extend(children.iter().flatten().map(Arc::as_ref));
            }
            StorageProducer::MappedMember { call, target, length, index, value } => {
                if index >= length || !storage_function_map_valid(program, plan, *call, *target, std::slice::from_ref(value)) { return false; }
                pending.extend(value.iter().map(Arc::as_ref));
            }
            StorageProducer::WriteSelection { write, depth, selector, target } => {
                let Some(source) = plan.storage_writes.get(write) else { return false; };
                if source.selectors.get(*depth).is_none_or(|expected| !storage_selector_matches(expected, selector))
                    || resolve_storage_owner(plan, StorageOwner::Proof(producer)).is_none() { return false; }
                pending.push(target.as_ref());
            }
            StorageProducer::EditedSequence { base, tuple, length, edits } => {
                if matches!(base.as_ref(), StorageProducer::EditedSequence { .. })
                    || sequence_owner_shape(plan, StorageOwner::Proof(base)) != Some((*tuple, *length)) || edits.is_empty() { return false; }
                pending.push(base.as_ref());
                let mut previous_end = 0;
                for edit in edits {
                    let Some(source) = plan.storage_writes.get(&edit.write) else { return false; };
                    let Some(expected) = source.selectors.get(edit.depth) else { return false; };
                    let Some((start, end)) = selection_bounds(&edit.selector, *length) else { return false; };
                    if edit.start < previous_end || edit.start < start || edit.end > end || edit.start >= edit.end
                        || !storage_selector_matches(expected, &edit.selector) { return false; }
                    if edit.depth + 1 == source.selectors.len() {
                        if !source.variable && edit.value.source() != source.value { return false; }
                    } else if !contains_storage_write(&edit.value, edit.write, edit.depth + 1) { return false; }
                    if matches!(edit.selector, StorageRead::Range { .. })
                        && sequence_owner_shape(plan, StorageOwner::Proof(&edit.value)) != Some((*tuple, end - start)) { return false; }
                    previous_end = edit.end;
                    pending.push(edit.value.as_ref());
                }
            }
            StorageProducer::BlockResult { block, value } => {
                let Some((result, variable)) = plan.block_result_sources.get(block) else { return false; };
                if !variable && value.source() != *result { return false; }
                pending.push(value.as_ref());
            }
            StorageProducer::Result { definition, write, call, value } => {
                let Some(source) = plan.result_writes.get(write) else { return false; };
                if source.definition != *definition
                    || (!source.variable && !source.conditional && value.source() != source.value)
                    || call.is_some_and(|call| !storage_result_call_matches(program, plan, call, *definition)) {
                    return false;
                }
                pending.push(value.as_ref());
            }
            StorageProducer::Read { read, selector, target, window } => {
                let Some(source) = plan.storage_reads.get(read) else { return false; };
                if (!source.variable && (target.source() != source.target || window.is_some()))
                    || !storage_read_matches(source, selector)
                    || resolve_storage_owner(plan, StorageOwner::Proof(producer)).is_none() { return false; }
                pending.push(target.as_ref());
            }
            StorageProducer::Map { source, entries, selected_only } => {
                let Some(root) = plan.map_sources.get(source) else { return false; };
                if *selected_only && entries.len() != 1 { return false; }
                if !selected_only && root.update && !entries.iter().any(|entry| entry.call == *source) { return false; }
                let mut previous: Option<&str> = None;
                let mut constructor_origins = HashSet::new();
                for entry in entries {
                    let Some(call) = plan.map_sources.get(&entry.call) else { return false; };
                    let Some(pair) = call.pairs.get(entry.pair) else { return false; };
                    if previous.is_some_and(|prior| prior >= entry.canonical.as_str())
                        || (!root.update && entry.call != *source)
                        || (!call.update && !constructor_origins.insert((entry.call, entry.pair)))
                        || pair.canonical.as_ref().is_some_and(|canonical| canonical != &entry.canonical) {
                        return false;
                    }
                    if let Some(key) = &entry.key {
                        if !pair.key.1 && key.source() != pair.key.0 { return false; }
                        pending.push(key.as_ref());
                    }
                    if let Some((write, depth)) = entry.write {
                        let Some(source) = plan.storage_writes.get(&write) else { return false; };
                        if source.selectors.get(depth).is_none_or(|selector| !storage_selector_matches(selector, &StorageRead::MapKey(entry.canonical.clone()))) { return false; }
                        if let Some(value) = &entry.value {
                            if depth + 1 == source.selectors.len() {
                                if !source.variable && value.source() != source.value { return false; }
                            } else if !contains_storage_write(value, write, depth + 1) { return false; }
                            pending.push(value.as_ref());
                        }
                    } else if let Some(value) = &entry.value {
                        if !pair.value.1 && value.source() != pair.value.0 { return false; }
                        pending.push(value.as_ref());
                    }
                    previous = Some(&entry.canonical);
                }
            }
            StorageProducer::Fields { fields, children } => {
                let Some(sources) = plan.field_sources.get(fields) else { return false; };
                let mut previous: Option<&str> = None;
                for (name, child) in children {
                    let Some((source, is_variable)) = sources.fields.get(name) else { return false; };
                    if previous.is_some_and(|prior| prior >= name.as_str())
                        || (!*is_variable && child.source() != *source) { return false; }
                    previous = Some(name);
                    pending.push(child.as_ref());
                }
            }
            _ => return false,
        }
    }
    true
}

pub(super) struct StorageLeaf<'a> {
    pub(super) saved: &'a ResourceValue,
    pub(super) kind: Option<ddonirang_core::platform::RecordFieldType>,
    pub(super) raw: bool,
}

// Visit the projected leaves in canonical value order. The paused value
// walker also uses this path for frozen function captures, so nested captures
// need no recursive call between the two position classifiers.
pub(super) fn visit_storage_producer_leaves<'a>(
    program: &DdnProgram, saved: &'a ResourceValue, producer: &StorageProducer,
    mut visit: impl FnMut(StorageLeaf<'a>),
) -> Result<(), SliceFailure> {
    let conflict = SliceFailure::CustodyConflict;
    if !storage_producer_valid(program, producer) { return Err(conflict); }
    let plan = program.numeric_constraint_plan.as_ref().ok_or(conflict)?;
    let mut pending = vec![(saved, StorageOwner::Proof(producer), false)];
    while let Some((saved, owner, raw)) = pending.pop() {
        let kind = match resolve_storage_owner(plan, owner).ok_or(conflict)? {
            StorageOwner::Proof(StorageProducer::Source(node)) => storage_source_kind(program, *node),
            StorageOwner::Proof(StorageProducer::Success { success }) => storage_success_kind(program, *success),
            StorageOwner::Source(node) => storage_source_kind(program, node),
            StorageOwner::Unproved => None,
            StorageOwner::EditedSequence { base, tuple, edits, start, end, .. } => {
                let items = match (raw, saved) {
                    (true, ResourceValue::Tuple { items, .. }) if tuple => items,
                    (true, ResourceValue::List(items)) if !tuple => items,
                    (false, ResourceValue::List(row)) => match row.as_slice() {
                        [ResourceValue::String(tag), ResourceValue::List(items)]
                            if tag == if tuple { "tuple" } else { "list" } => items,
                        _ => return Err(conflict),
                    },
                    _ => return Err(conflict),
                };
                if items.len() != end - start { return Err(conflict); }
                for (index, item) in items.iter().enumerate().rev() {
                    pending.push((item, edited_sequence_member(base, edits, start + index).ok_or(conflict)?, raw));
                }
                continue;
            }
            StorageOwner::MappedSequence { children, start, end, .. } => {
                let items = match (raw, saved) {
                    (true, ResourceValue::List(items)) => items,
                    (false, ResourceValue::List(row)) => match row.as_slice() {
                        [ResourceValue::String(tag), ResourceValue::List(items)] if tag == "list" => items,
                        _ => return Err(conflict),
                    },
                    _ => return Err(conflict),
                };
                if items.len() != end - start { return Err(conflict); }
                for (item, proof) in items.iter().zip(&children[start..end]).rev() {
                    pending.push((item, proof.as_deref().map_or(StorageOwner::Unproved, StorageOwner::Proof), raw));
                }
                continue;
            }
            StorageOwner::Sequence { sequence, children, start, end } => {
                let (tuple, sources) = plan.sequence_sources.get(&sequence).ok_or(conflict)?;
                let items = match (raw, saved) {
                    (true, ResourceValue::Tuple { items, .. }) if *tuple => items,
                    (true, ResourceValue::List(items)) if !*tuple => items,
                    (false, ResourceValue::List(row)) => match row.as_slice() {
                        [ResourceValue::String(tag), ResourceValue::List(items)]
                            if tag == if *tuple { "tuple" } else { "list" } => items,
                        _ => return Err(conflict),
                    },
                    _ => return Err(conflict),
                };
                if items.len() != end - start { return Err(conflict); }
                let first_proof = children.partition_point(|(index, _)| *index < start);
                let last_proof = children.partition_point(|(index, _)| *index < end);
                let mut proofs = children[first_proof..last_proof].iter().rev().peekable();
                for (index, item) in items.iter().enumerate().rev() {
                    let index = start + index;
                    let owner = if proofs.peek().is_some_and(|(child, _)| *child == index) {
                        let (_, proof) = proofs.next().ok_or(conflict)?;
                        StorageOwner::Proof(proof.as_ref())
                    } else {
                        StorageOwner::Source(sources[index].0)
                    };
                    pending.push((item, owner, raw));
                }
                continue;
            }
            StorageOwner::Proof(StorageProducer::Map { entries, selected_only, .. }) => {
                if *selected_only { return Err(conflict); }
                let pairs: Vec<(String, &ResourceValue, &ResourceValue)> = match (raw, saved) {
                    (true, ResourceValue::Map(items)) => items.iter().map(|(key, entry)| (key.clone(), &entry.key, &entry.value)).collect(),
                    (false, ResourceValue::List(row)) => {
                        let [ResourceValue::String(tag), items] = row.as_slice() else { return Err(conflict); };
                        if tag != "map" { return Err(conflict); }
                        let (names, values) = super::value_bridge::read_paused_fields(items, |name| Ok(name.to_owned())).map_err(|_| conflict)?;
                        names.into_iter().zip(values).map(|(name, value)| {
                            let ResourceValue::List(pair) = value else { return Err(conflict); };
                            let [key, value] = pair.as_slice() else { return Err(conflict); };
                            Ok((name, key, value))
                        }).collect::<Result<Vec<_>, _>>()?
                    }
                    _ => return Err(conflict),
                };
                if pairs.len() != entries.len() { return Err(conflict); }
                for ((name, key, value), entry) in pairs.into_iter().zip(entries).rev() {
                    if name != entry.canonical { return Err(conflict); }
                    pending.push((value, entry.value.as_deref().map_or(StorageOwner::Unproved, StorageOwner::Proof), raw));
                    pending.push((key, entry.key.as_deref().map_or(StorageOwner::Unproved, StorageOwner::Proof), raw));
                }
                continue;
            }
            StorageOwner::Proof(StorageProducer::Fields { fields, children }) => {
                use crate::numeric_constraint_plan::StorageFieldCarrier as Carrier;
                let sources = plan.field_sources.get(fields).ok_or(conflict)?;
                let wrapper = if raw { None } else if let ResourceValue::List(row) = saved {
                    match row.as_slice() {
                        [ResourceValue::String(tag), value] => Some((tag.as_str(), value)),
                        _ => None,
                    }
                } else { None };
                let named: Vec<(String, &ResourceValue, bool)> = match (&sources.carrier, wrapper) {
                    (Carrier::Sum { owner, branch }, Some(("sum", ResourceValue::List(parts)))) => {
                        let [ResourceValue::String(saved_owner), ResourceValue::String(saved_branch), fields] = parts.as_slice()
                            else { return Err(conflict); };
                        if owner != saved_owner || branch != saved_branch { return Err(conflict); }
                        let (names, values) = super::value_bridge::read_paused_fields(fields, |name| Ok(name.to_owned())).map_err(|_| conflict)?;
                        names.into_iter().zip(values).map(|(name, value)| (name, value, false)).collect()
                    }
                    (Carrier::Pack, Some(("pack", fields))) => {
                        let (names, values) = super::value_bridge::read_paused_fields(fields, |name| Ok(name.to_owned())).map_err(|_| conflict)?;
                        names.into_iter().zip(values).map(|(name, value)| (name, value, false)).collect()
                    }
                    (Carrier::Record { owner }, Some(("registered-record", ResourceValue::List(parts)))) => {
                        use ddonirang_core::platform::RecordFieldType as R;
                        let [ResourceValue::Bytes(bytes), fields] = parts.as_slice() else { return Err(conflict); };
                        let schema = crate::unit_wire::decode_recorded_field_type(bytes.as_slice()).map_err(|_| conflict)?;
                        let R::Record { fields: types } = &schema else { return Err(conflict); };
                        let (names, values) = super::value_bridge::read_paused_fields(fields, |name| Ok(name.to_owned())).map_err(|_| conflict)?;
                        if !types.keys().eq(names.iter()) || !super::value_bridge::record_schema_matches(program, owner, types) { return Err(conflict); }
                        names.into_iter().zip(values).map(|(name, value)| (name, value, false)).collect()
                    }
                    (Carrier::Record { owner }, Some(("value", _))) | (Carrier::Record { owner }, None) if raw || wrapper.is_some() => {
                        // The ordinary record carrier stores its children without paused wrappers.
                        let record = if raw { saved } else { wrapper.map(|(_, value)| value).ok_or(conflict)? };
                        let ResourceValue::Record { field_types, fields } = record else { return Err(conflict); };
                        if !field_types.keys().eq(fields.keys()) || !super::value_bridge::record_schema_matches(program, owner, field_types) { return Err(conflict); }
                        fields.iter().map(|(name, value)| (name.clone(), value, true)).collect()
                    }
                    _ => return Err(conflict),
                };
                if !sources.fields.keys().eq(named.iter().map(|(name, _, _)| name)) { return Err(conflict); }
                let mut proofs = children.iter().rev().peekable();
                for (name, value, child_raw) in named.into_iter().rev() {
                    let owner = if proofs.peek().is_some_and(|(child, _)| *child == name) {
                        let (_, proof) = proofs.next().ok_or(conflict)?;
                        StorageOwner::Proof(proof.as_ref())
                    } else { StorageOwner::Source(sources.fields[&name].0) };
                    pending.push((value, owner, child_raw));
                }
                continue;
            }
            StorageOwner::Proof(StorageProducer::Sequence { .. } | StorageProducer::MappedSequence { .. } | StorageProducer::MappedMember { .. } | StorageProducer::Read { .. } | StorageProducer::Result { .. } | StorageProducer::BlockResult { .. } | StorageProducer::EditedSequence { .. } | StorageProducer::WriteSelection { .. })
            | StorageOwner::Selected(..) | StorageOwner::SelectedIndex(..) => return Err(conflict),
        };
        visit(StorageLeaf { saved, kind, raw });
    }
    Ok(())
}

pub(super) fn storage_producer_positions(program: &DdnProgram, saved: &ResourceValue, producer: &StorageProducer)
    -> Result<BTreeSet<usize>, SliceFailure> {
    let mut positions = BTreeSet::new();
    let mut offset = 0;
    visit_storage_producer_leaves(program, saved, producer, |StorageLeaf { saved, kind, raw }| {
        let (count, found) = if raw {
            saved.saved_small_integer_layout_with_records(kind.as_ref(), |fields| super::value_bridge::record_schema_declared(program, fields))
        } else {
            (saved.saved_small_integer_layout(None).0, super::value_bridge::paused_integer_positions(program, saved, kind.as_ref()))
        };
        positions.extend(found.into_iter().map(|position| offset + position));
        offset += count;
        if let Some(kind) = kind { kind.drop_stack_safe(); }
    })?;
    Ok(positions)
}

pub(super) fn validate_binding_storage_producers(program: &DdnProgram, scope: &BindingTypeScope) -> Result<(), SliceFailure> {
    for (name, (kind, _)) in scope.iter() {
        if let Some(producer) = scope.producer(name) {
            if !broad_storage_binding(program, kind) || !storage_producer_valid(program, producer) {
                return Err(SliceFailure::CustodyConflict);
            }
        }
    }
    Ok(())
}

pub(super) fn binding_paused_integer_positions(program: &DdnProgram, value: &ResourceValue,
    scope: &BindingTypeScope, name: &str) -> Result<BTreeSet<usize>, SliceFailure> {
    let Some((kind, _)) = scope.get(name) else { return Ok(BTreeSet::new()); };
    let mut positions = super::expression_execution::declared_paused_integer_positions(program, value, kind);
    if let Some(producer) = scope.producer(name) {
        positions.extend(storage_producer_positions(program, value, producer)?);
    }
    Ok(positions)
}

// This supply keeps the value that was displaced by each declaration. Resolve
// its type in the owning frame before that declaration's scope, never in the
// current inner scope (whose same spelling can name a different type).
fn lexical_previous_integer_positions(
    program: &DdnProgram,
    types: &[Rc<BindingTypeScope>],
    bodies: &[ResourceValue],
) -> Result<FrameIntegerPositions, SliceFailure> {
    let invalid = SliceFailure::InvalidInput;
    let mut previous_scope = None;
    let mut offset = 0;
    let mut leaves = BTreeSet::new();
    for body in bodies {
        let ResourceValue::List(fields) = body else { return Err(invalid); };
        let [floor, index, ResourceValue::List(rows)] = fields.as_slice() else { return Err(invalid); };
        let floor = usize::try_from(read_slice_index(floor)?).map_err(|_| invalid)?;
        let index = usize::try_from(read_slice_index(index)?).map_err(|_| invalid)?;
        if floor > index || index >= types.len() || previous_scope.is_some_and(|(prior, prior_floor)| {
            index <= prior || (floor != index && floor != prior_floor)
        }) { return Err(SliceFailure::CustodyConflict); }
        previous_scope = Some((index, floor));
        let mut previous_name: Option<&str> = None;
        for row in rows {
            let ResourceValue::List(fields) = row else { return Err(invalid); };
            let [ResourceValue::String(name), value] = fields.as_slice() else { return Err(invalid); };
            if name.is_empty() || previous_name.is_some_and(|prior| prior >= name.as_str()) {
                return Err(invalid);
            }
            previous_name = Some(name);
            if !matches!(value, ResourceValue::None) {
                // A prior local is displaced only by a definition in this scope.
                if !types[index].contains_key(name) { return Err(SliceFailure::CustodyConflict); }
                let roles = match types[floor..index].iter().rev().find(|scope| scope.contains_key(name)) {
                    Some(scope) => binding_paused_integer_positions(program, value, scope, name)?,
                    None => super::value_bridge::paused_integer_positions(program, value, None),
                };
                leaves.extend(roles.into_iter().map(|leaf| offset + leaf));
            }
            offset += value.saved_small_integer_layout(None).0;
        }
    }
    Ok(if leaves.is_empty() { FrameIntegerPositions::new() } else { FrameIntegerPositions::from([("bodies".into(), leaves)]) })
}

impl<'a> EvalContext<'a> {

    pub(super) fn encode_paused_lexical_scopes(&self) -> Result<Vec<u8>, SliceFailure> {
        let constants = self.const_scopes.iter().map(|scope| {
            let ordered = scope.iter().map(String::as_str).collect::<BTreeSet<_>>();
            ResourceValue::List(ordered.into_iter().map(|name| ResourceValue::String(name.into())).collect())
        }).collect();
        let types = self.binding_type_scopes.iter().map(|scope| encode_binding_type_scope(scope))
            .collect::<Result<Vec<_>, _>>()?;
        let bodies = self.local_body_scopes.iter().map(|scope| {
            let previous = scope.previous.iter().map(|(name, value)| {
                let saved = value.as_ref().map(save_paused_runtime_value).transpose()?.unwrap_or(ResourceValue::None);
                Ok((name.clone(), saved))
            }).collect::<Result<FrameLocalValues, SliceFailure>>()?;
            Ok(ResourceValue::List(vec![slice_index(scope.type_floor as u64), slice_index(scope.scope_index as u64), sorted_scope_rows(previous)]))
        }).collect::<Result<Vec<_>, SliceFailure>>()?;
        let root = sorted_scope_rows(self.root_binding_types.iter()
            .map(|(name, kind)| (name.clone(), ResourceValue::String(kind.clone()))).collect());
        let patterns = self.sum_pattern_bindings.iter().cloned().map(ResourceValue::String).collect();
        let roles = lexical_previous_integer_positions(self.program, &self.binding_type_scopes, &bodies)?;
        encode_paused_locals_with_positions(&[FrameLocalValues::from([
            ("constants".into(), ResourceValue::List(constants)),
            ("types".into(), ResourceValue::List(types)),
            ("bodies".into(), ResourceValue::List(bodies)),
            ("root".into(), root),
            ("patterns".into(), ResourceValue::List(patterns)),
        ])], &[roles], self.live_slice.is_some_and(|slice| slice.ordinary))
    }

    pub(super) fn restore_paused_lexical_scopes(&mut self, bytes: &[u8], seal: &[u8; 32]) -> Result<(), SliceFailure> {
        let invalid = SliceFailure::InvalidInput;
        let (frames, actual_roles) = check_paused_locals_positions(bytes, seal, 1, self.live_slice.is_some_and(|slice| slice.ordinary), true)?;
        let [frame] = <[FrameLocalValues; 1]>::try_from(frames).map_err(|_| invalid)?;
        if frame.len() != 5 { return Err(invalid); }
        let list = |name| match frame.get(name) {
            Some(ResourceValue::List(values)) => Ok(values.as_slice()),
            _ => Err(invalid),
        };
        let constants = list("constants")?.iter().map(|scope| {
            let ResourceValue::List(names) = scope else { return Err(invalid); };
            let mut result = HashSet::new();
            let mut previous: Option<&str> = None;
            for name in names {
                let ResourceValue::String(name) = name else { return Err(invalid); };
                if name.is_empty() || previous.is_some_and(|key| key >= name.as_str()) { return Err(invalid); }
                previous = Some(name);
                result.insert(name.clone());
            }
            Ok(Rc::new(result))
        }).collect::<Result<Vec<_>, _>>()?;
        let types = list("types")?.iter()
            .map(|saved| {
                let scope = decode_binding_type_scope(saved)?;
                validate_binding_storage_producers(self.program, &scope)?;
                Ok(Rc::new(scope))
            }).collect::<Result<Vec<_>, SliceFailure>>()?;
        // The world/root type scope precedes all paired local scopes.
        if types.len().checked_sub(1) != Some(constants.len()) { return Err(invalid); }
        let saved_bodies = list("bodies")?;
        let expected_roles = lexical_previous_integer_positions(self.program, &types, saved_bodies)?;
        if actual_roles.as_slice() != [expected_roles] { return Err(SliceFailure::CustodyConflict); }
        let bodies = saved_bodies.iter().map(|scope| {
            let ResourceValue::List(fields) = scope else { return Err(invalid); };
            let [floor, index, previous] = fields.as_slice() else { return Err(invalid); };
            let type_floor = usize::try_from(read_slice_index(floor)?).map_err(|_| invalid)?;
            let scope_index = usize::try_from(read_slice_index(index)?).map_err(|_| invalid)?;
            let previous = read_scope_rows(previous, |value| match value {
                ResourceValue::None => Ok(None),
                value => restore_paused_runtime_value_with_source(value, PausedViewSource::context(self)).map(Some),
            })?;
            Ok(Rc::new(LocalBodyScope { previous, type_floor, scope_index }))
        }).collect::<Result<Vec<_>, _>>()?;
        let root = read_scope_rows(frame.get("root").ok_or(invalid)?, |value| match value {
            ResourceValue::String(kind) => Ok(kind.clone()),
            _ => Err(invalid),
        })?;
        let patterns = list("patterns")?.iter().map(|value| match value {
            ResourceValue::String(name) => Ok(name.clone()),
            _ => Err(invalid),
        }).collect::<Result<Vec<_>, _>>()?;
        self.const_scopes = constants;
        self.binding_type_scopes = types;
        self.local_body_scopes = bodies;
        self.root_binding_types = root;
        self.sum_pattern_bindings = patterns;
        Ok(())
    }


    pub(super) fn new(
        program: &'a DdnProgram,
        world: &'a NuriWorld,
        defaults: &'a HashMap<String, Value>,
        param_overrides: Option<&'a BTreeMap<String, Value>>,
        input: InputState,
        rng_seed: u64,
        tick_id: u64,
        project_asset_registry: Option<&'a gate0_registry::ProjectAssetRegistry>,
    ) -> Self {
        Self::new_with_work_cost(
            program,
            world,
            defaults,
            param_overrides,
            input,
            rng_seed,
            tick_id,
            project_asset_registry,
            Rc::new(RefCell::new(WorkCostMeter::default())),
            ddonirang_lang::DEFAULT_ASYNC_QUEUE_CAPACITY,
            InternalDdnRunnerDispatchState::default(),
        )
    }

    pub(super) fn new_with_work_cost(
        program: &'a DdnProgram,
        world: &'a NuriWorld,
        defaults: &'a HashMap<String, Value>,
        param_overrides: Option<&'a BTreeMap<String, Value>>,
        input: InputState,
        rng_seed: u64,
        tick_id: u64,
        project_asset_registry: Option<&'a gate0_registry::ProjectAssetRegistry>,
        work_cost: Rc<RefCell<WorkCostMeter>>,
        async_queue_capacity: usize,
        internal_dispatch: InternalDdnRunnerDispatchState,
    ) -> Self {
        Self {
            active_function_graph:None,
            source_root_values:Default::default(),
            active_function_sources:None,
            program,
            subject_stage:None,
            result_emissions: Default::default(),
            source_span_cache: Rc::new(RefCell::new(HashMap::new())),
            contract_condition_spans: None,
            tuple_type_plan: Rc::new(crate::tuple_saved_type_plan::TupleSavedTypePlan::default()),
            world,
            defaults,
            param_overrides,
            resources: ValueBindings::default(),
            input,
            logical_input: None,
            source_read_scope: None,
            input_reads: Rc::new(RefCell::new(BTreeSet::new())),
            control_pressed: None,
            control_released: None,
            patch_ops: PatchLog::default(),
            guard_rejected: false,
            aborted: false,
            short_promise_abort: None,
            promise_values: Default::default(),
            cancelled_outputs: Vec::new(),
            current_seed_name: None,
            pure_seed_depth: 0,
            active_callable_name: None,
            project_entry_seed: None,
            work_end_requested: false,
            start_occurrences: None,
            invocation_ordinal: 0,
            result_place_frames: Vec::new(),
            current_owner_identity: None,
            pending_async_signals: LogicalAsyncQueue::with_capacity(async_queue_capacity),
            async_outbox: StagedDeliveryOutbox::default(),
            async_wait_receipts: Vec::new(),
            rng_state: rng_seed,
            flow_stack: Vec::new(),
            tick_id,
            const_scopes: Vec::new(),
            binding_type_scopes: vec![Rc::new(BindingTypeScope::new())],
            completed_storage_producer: None,
            local_body_scopes: Vec::new(),
            pending_top_level_decl_names: program.top_level_decl_names.clone(),
            factor_route_counts: BTreeMap::new(),
            factor_bits_total: 0,
            factor_bits_min: None,
            factor_bits_max: 0,
            public_observations: Vec::new(),
            explicit_nfc_provenance: Vec::new(),
            display_outputs: Vec::new(),
            root_program_active: false,
            compatibility_lifecycle: CompatibilityLifecycle::from_program(&program.program),
            derived_initialized: false,
            root_binding_types: HashMap::new(),
            sum_definitions: program.program.root_stmts.iter().filter_map(|stmt|match stmt {
                Stmt::SumDefinition {name,branches,..} => Some((name.clone(),branches.clone())),
                _ => None,
            }).collect(),
            sum_pattern_bindings: Vec::new(),
            project_asset_registry,
            source_bound_binary_assets: None,
            work_cost,
            live_slice: None,
            slice_source: std::cell::OnceCell::new(),
            internal_dispatch,
        }
    }

    pub(super) fn resolve_asset_handle(&self, path: &str) -> Result<ResourceHandle, EvalError> {
        match self.project_asset_registry {
            Some(registry) => registry.resolve_handle(path).map_err(EvalError::from),
            None => gate0_registry::resolve_asset_handle(path).map_err(EvalError::from),
        }
    }

    pub(super) fn enter_const_scope(&mut self) {
        self.const_scopes.push(Rc::new(HashSet::new()));
        self.binding_type_scopes.push(Rc::new(BindingTypeScope::new()));
    }

    pub(super) fn exit_const_scope(&mut self) {
        self.const_scopes.pop();
        self.binding_type_scopes.pop();
    }

    pub(super) fn declare_binding_type(&mut self, name: &str, type_ref: &TypeRef) {
        self.current_binding_types_mut()
            .insert(name.to_string(), (type_ref.clone(), false));
    }

    pub(super) fn current_binding_types_mut(&mut self) -> &mut BindingTypeScope {
        Rc::make_mut(self.binding_type_scopes.last_mut().expect("root binding scope"))
    }

    pub(super) fn local_storage_producer(&self, name: &str) -> Option<&StorageProducer> {
        let floor = self.local_body_scopes.last().map(|scope| scope.type_floor)
            .unwrap_or(self.binding_type_scopes.len().saturating_sub(1));
        self.binding_type_scopes.get(floor..)?.iter().rev()
            .find(|scope| scope.contains_key(name)).and_then(|scope| scope.producer(name))
    }

    // A local copy inherits the producer of the value it actually read.
    // An assignment computes this before replacing the destination binding.
    pub(super) fn source_storage_producer(&self, locals: &ValueBindings, expression: &ddonirang_lang::Expr) -> Option<StorageProducer> {
        if let ddonirang_lang::ExprKind::Var(name) = &expression.kind {
            if locals.contains_key(name) {
                if let Some(producer) = self.local_storage_producer(name) { return Some(producer.clone()); }
            }
        }
        known_storage_producer(self.program, expression.id).then_some(StorageProducer::Source(expression.id))
    }

    pub(super) fn freeze_local_storage(&self, body: NodeId, captured: &HashMap<String, Value>)
        -> Arc<BTreeMap<String, StorageProducer>> {
        let Some(plan) = self.program.numeric_constraint_plan.as_ref() else { return Arc::default(); };
        let Some(bindings) = plan.lambda_capture_bindings.get(&body) else { return Arc::default(); };
        Arc::new(captured.keys().filter_map(|name| {
            let owner = bindings.get(name)?;
            let kind = plan.bindings.get(owner)?;
            if !broad_storage_binding(self.program, kind) { return None; }
            self.local_storage_producer(name).map(|producer| (name.clone(), producer.clone()))
        }).collect())
    }

    pub(super) fn evaluated_storage_producer(&self, locals: &ValueBindings, expression: &ddonirang_lang::Expr) -> Option<StorageProducer> {
        self.completed_storage_producer.as_ref().filter(|(source, _)| *source == expression.id)
            .map(|(_, producer)| producer.clone()).or_else(|| self.source_storage_producer(locals, expression))
    }

    pub(super) fn result_storage_producer(&self, locals: &ValueBindings, write: NodeId, expression: &Expr, conditional: bool) -> Option<StorageProducer> {
        let frame = self.result_place_frames.last()?;
        let definition = frame.definition_id?;
        if !frame.result_type.as_ref().is_some_and(|kind| broad_storage_binding(self.program, kind)) { return None; }
        let plan = self.program.numeric_constraint_plan.as_ref()?;
        let source = plan.result_writes.get(&write)?;
        if source.definition != definition || source.value != expression.id || source.conditional != conditional { return None; }
        let mut value = if conditional { self.success_storage_producer(locals, expression)? }
            else { self.evaluated_storage_producer(locals, expression)? };
        // Repeatedly passing a value through a broad variable retains its
        // actual leaf producer without accumulating transparent call history.
        if source.variable {
            while let StorageProducer::Result { value: inner, .. } | StorageProducer::BlockResult { value: inner, .. } = &value { value = inner.as_ref().clone(); }
        }
        let producer = StorageProducer::Result { definition, write, call: None, value: Arc::new(value) };
        storage_producer_valid(self.program, &producer).then_some(producer)
    }

    pub(super) fn block_result_storage_producer(&self, locals: &ValueBindings, block: NodeId, tail: &Expr) -> Option<StorageProducer> {
        let plan = self.program.numeric_constraint_plan.as_ref()?;
        let (result, variable) = plan.block_result_sources.get(&block)?;
        if *result != tail.id { return None; }
        let mut producer = self.evaluated_storage_producer(locals, tail)?;
        if *variable {
            while let StorageProducer::Result { value, .. } | StorageProducer::BlockResult { value, .. } = &producer { producer = value.as_ref().clone(); }
        }
        let proof = StorageProducer::BlockResult { block, value: Arc::new(producer) };
        storage_producer_valid(self.program, &proof).then_some(proof)
    }

    /// Whether 없음 from this `해서` stage is its answer. A callable that declares
    /// no result has no answer, so the flow keeps the value before it.
    pub(super) fn pipe_stage_has_answer(&self, stage: &Expr) -> bool {
        let ExprKind::Call { func, .. } = &stage.kind else { return true; };
        match self.program.functions.get(func) {
            Some(seed) => seed.result_type.is_some() || matches!(seed.seed_kind, SeedKind::ValueFunc),
            None => ddonirang_lang::stdlib::canonicalize_stdlib_alias(func) != "각각돌며",
        }
    }

    pub(super) fn call_result_storage_producer(&self, call: NodeId, result: &StorageProducer) -> Option<StorageProducer> {
        let StorageProducer::Result { definition, write, call: None, value } = result else { return None; };
        let producer = StorageProducer::Result { definition: *definition, write: *write, call: Some(call), value: value.clone() };
        storage_producer_valid(self.program, &producer).then_some(producer)
    }

    fn sequence_write_selector(&self, collection: &Value, selection: &EvaluatedIndexedSelection) -> Option<StorageRead> {
        if let (Value::Map(entries), EvaluatedIndexedSelection::Single { value, .. }) = (collection, selection) {
            return self.stored_key_name(entries, value).map(StorageRead::MapKey);
        }
        let length = match collection { Value::List(items) | Value::Tuple(items) => items.len(), _ => return None };
        let selector = match selection {
            EvaluatedIndexedSelection::Single { value, static_index } => StorageRead::Index(if matches!(collection, Value::Tuple(_)) { (*static_index)? } else { value_to_index(value).ok()? }),
            EvaluatedIndexedSelection::Range { start, end, .. } => StorageRead::Range { start: usize::try_from(*start).ok()?, end: usize::try_from(*end).ok()? },
            _ => return None,
        };
        selection_bounds(&selector, length)?;
        Some(selector)
    }

    // A callback argument receives the actual selected element's source rather
    // than inferring its storage role from its value or the caller's name.
    pub(super) fn function_map_argument_producer(&self, input: Option<&StorageProducer>, index: usize) -> Option<StorageProducer> {
        let plan = self.program.numeric_constraint_plan.as_ref()?;
        let owner = resolve_storage_owner(plan, StorageOwner::SelectedIndex(input?, index))?;
        let proof = match owner {
            StorageOwner::Proof(proof) => proof.clone(),
            StorageOwner::Source(node) => StorageProducer::Source(node),
            StorageOwner::Sequence { sequence, children, start: 0, end } if plan.sequence_sources.get(&sequence)?.1.len() == end =>
                StorageProducer::Sequence { sequence, children: children.to_vec() },
            StorageOwner::EditedSequence { base, tuple, length, edits, start: 0, end } if length == end =>
                StorageProducer::EditedSequence { base: Arc::new(base.clone()), tuple, length, edits: edits.to_vec() },
            StorageOwner::MappedSequence { call, target, children, start: 0, end } if children.len() == end =>
                StorageProducer::MappedSequence { call, target, children: children.to_vec() },
            _ => return None,
        };
        storage_producer_valid(self.program, &proof).then_some(proof)
    }

    pub(super) fn selected_write_producer(&self, write: NodeId, depth: usize, collection: &Value,
        selection: &EvaluatedIndexedSelection, base: Option<&StorageProducer>) -> Option<StorageProducer> {
        let base = base?;
        let selector = self.sequence_write_selector(collection, selection)?;
        let plan = self.program.numeric_constraint_plan.as_ref()?;
        let source = plan.storage_writes.get(&write)?;
        if !storage_selector_matches(source.selectors.get(depth)?, &selector) { return None; }
        // Reuse a known child owner, avoiding a history of selected parents.
        let owner = resolve_storage_owner(plan, StorageOwner::Selected(base, &selector))?;
        match owner {
            StorageOwner::Proof(proof) => Some(proof.clone()),
            StorageOwner::Source(node) => Some(StorageProducer::Source(node)),
            StorageOwner::Unproved => None,
            StorageOwner::Sequence { sequence, children, start: 0, end } if plan.sequence_sources.get(&sequence)?.1.len() == end =>
                Some(StorageProducer::Sequence { sequence, children: children.to_vec() }),
            StorageOwner::EditedSequence { base, tuple, length, edits, start: 0, end } if length == end =>
                Some(StorageProducer::EditedSequence { base: Arc::new(base.clone()), tuple, length, edits: edits.to_vec() }),
            StorageOwner::MappedSequence { call, target, children, start: 0, end } if children.len() == end =>
                Some(StorageProducer::MappedSequence { call, target, children: children.to_vec() }),
            _ => Some(StorageProducer::WriteSelection { write, depth, selector, target: Arc::new(base.clone()) }),
        }
    }

    pub(super) fn rebuilt_sequence_producer(&self, write: NodeId, depth: usize, collection: &Value,
        selection: &EvaluatedIndexedSelection, base: Option<StorageProducer>, replacement: Option<StorageProducer>) -> Option<StorageProducer> {
        let base = base?;
        let plan = self.program.numeric_constraint_plan.as_ref()?;
        let selector = self.sequence_write_selector(collection, selection)?;
        if let (Value::Map(actual), StorageRead::MapKey(key)) = (collection, &selector) {
            let StorageOwner::Proof(StorageProducer::Map { source, entries, selected_only: false }) = resolve_storage_owner(plan, StorageOwner::Proof(&base))? else { return None; };
            if !actual.keys().eq(entries.iter().map(|entry| &entry.canonical)) { return None; }
            let index = entries.binary_search_by(|entry| entry.canonical.cmp(key)).ok()?;
            let mut entries = entries.clone();
            entries[index].value = replacement.map(Arc::new);
            entries[index].write = Some((write, depth));
            let producer = StorageProducer::Map { source: *source, entries, selected_only: false };
            return storage_producer_valid(self.program, &producer).then_some(producer);
        }
        let value = replacement?;
        let (tuple, length) = match collection { Value::Tuple(items) => (true, items.len()), Value::List(items) => (false, items.len()), _ => return None };
        if sequence_owner_shape(plan, StorageOwner::Proof(&base)) != Some((tuple, length)) { return None; }
        let (start, end) = selection_bounds(&selector, length)?;
        if start == end { return Some(base); }
        let source = plan.storage_writes.get(&write)?;
        if depth + 1 < source.selectors.len() && self.selected_write_producer(write, depth, collection, selection, Some(&base)).as_ref() == Some(&value) {
            return Some(base);
        }
        let (base, previous) = match &base {
            StorageProducer::EditedSequence { base, edits, .. } => (base.clone(), edits.clone()),
            _ => (Arc::new(base), Vec::new()),
        };
        let mut edits = Vec::new();
        for edit in previous {
            if edit.end <= start || edit.start >= end { edits.push(edit); continue; }
            if edit.start < start { edits.push(StorageSequenceEdit { end: start, ..edit.clone() }); }
            if edit.end > end { edits.push(StorageSequenceEdit { start: end, ..edit }); }
        }
        edits.push(StorageSequenceEdit { write, depth, selector, start, end, value: Arc::new(value) });
        edits.sort_by_key(|edit| edit.start);
        let producer = StorageProducer::EditedSequence { base, tuple, length, edits };
        storage_producer_valid(self.program, &producer).then_some(producer)
    }

    pub(super) fn map_call_storage_producer(&self, call: NodeId, values: &[Option<Value>],
        proofs: &[Option<StorageProducer>]) -> Option<StorageProducer> {
        let plan = self.program.numeric_constraint_plan.as_ref()?;
        if let Some(source) = plan.map_sources.get(&call) {
            let mut keys: BTreeMap<String, &Value> = BTreeMap::new();
            let mut index = NumberKeyIndex::default();
            let mut entries: BTreeMap<String, StorageMapEntry> = if source.update {
                let Value::Map(actual) = values.first()?.as_ref()? else { return None; };
                keys.extend(actual.iter().map(|(name, entry)| (name.clone(), &entry.key)));
                let base = proofs.first()?.as_ref()?;
                let StorageOwner::Proof(StorageProducer::Map { entries, selected_only: false, .. }) = resolve_storage_owner(plan, StorageOwner::Proof(base))? else { return None; };
                if !actual.keys().eq(entries.iter().map(|entry| &entry.canonical)) { return None; }
                entries.iter().map(|entry| (entry.canonical.clone(), entry.clone())).collect()
            } else { BTreeMap::new() };
            let offset = usize::from(source.update);
            for pair in 0..source.pairs.len() {
                let key = offset + pair * 2;
                let value = values.get(key)?.as_ref()?;
                let written = map_key_canon(value);
                let canonical = if keys.contains_key(&written) { written.clone() } else {
                    self.indexed_number_key(&mut index, &keys, value, |key| *key, map_key_canon).ok()?.unwrap_or_else(|| written.clone())
                };
                // The entry keeps the key it was first stored under. This call
                // proves its new value, but not a key in another form.
                let proved = canonical == written;
                if proved { keys.entry(written).or_insert(value); }
                let entry = StorageMapEntry {
                    canonical: canonical.clone(), call, pair, write: None,
                    key: if proved { proofs.get(key)?.clone().map(Arc::new) } else { None },
                    value: proofs.get(key + 1)?.clone().map(Arc::new),
                };
                entries.insert(canonical, entry);
            }
            let producer = StorageProducer::Map { source: call, entries: entries.into_values().collect(), selected_only: false };
            return storage_producer_valid(self.program, &producer).then_some(producer);
        }
        if let Some(crate::numeric_constraint_plan::StorageReadSource {
            selector: crate::numeric_constraint_plan::StorageReadSelector::MapLookup { target_slot, key_slot, .. }, ..
        }) = plan.storage_reads.get(&call) {
            let Value::Map(entries) = values.get(*target_slot)?.as_ref()? else { return None; };
            if let Some(key) = self.stored_key_name(entries, values.get(*key_slot)?.as_ref()?) {
                return self.read_storage_producer(call, StorageRead::MapKey(key), proofs.get(*target_slot)?.clone());
            }
        }
        None
    }

    pub(super) fn read_storage_producer(&self, read: NodeId, selector: StorageRead, target: Option<StorageProducer>) -> Option<StorageProducer> {
        let plan = self.program.numeric_constraint_plan.as_ref()?;
        let target = target?;
        let source = plan.storage_reads.get(&read)?;
        if (!source.variable && target.source() != source.target) || !storage_read_matches(source, &selector) { return None; }
        // A variable may hold a previously read range. Repeated selection
        // of that range must not retain one historical proof per iteration.
        let (target, window) = match &target {
            StorageProducer::MappedSequence { call, target, children } if matches!(selector, StorageRead::Index(_)) => {
                let StorageRead::Index(index) = &selector else { unreachable!() };
                // A read followed by another map may retain this value many
                // times. Keep one actual callback result, not the past list.
                (Arc::new(StorageProducer::MappedMember {
                    call: *call, target: *target, length: children.len(), index: *index,
                    value: children.get(*index)?.clone(),
                }), None)
            }
            StorageProducer::Map { source, entries, selected_only: false } => {
                let key = match &selector {
                    StorageRead::MapKey(key) => key.clone(),
                    StorageRead::Field(field) => map_key_canon(&Value::String(field.clone())),
                    _ => return None,
                };
                let index = entries.binary_search_by(|entry| entry.canonical.cmp(&key)).ok()?;
                // A scalar read need not retain every other map entry. The
                // issued entry and its source call still prove the actual
                // selected key and value after repeated functional inserts.
                (Arc::new(StorageProducer::Map {
                    source: *source, entries: vec![entries[index].clone()], selected_only: true,
                }), None)
            }
            StorageProducer::Read { selector: StorageRead::Range { start, end }, target: original, window, .. }
                if source.variable && matches!(selector, StorageRead::Index(_) | StorageRead::Range { .. }) => {
                let origin = window.map_or(0, |(start, _)| start);
                (original.clone(), Some((origin.checked_add(*start)?, origin.checked_add(*end)?)))
            }
            _ => (Arc::new(target), None),
        };
        let producer = StorageProducer::Read { read, selector, target, window };
        resolve_storage_owner(plan, StorageOwner::Proof(&producer))?;
        Some(producer)
    }

    pub(super) fn success_storage_producer(&self, locals: &ValueBindings, expression: &ddonirang_lang::Expr) -> Option<StorageProducer> {
        use crate::numeric_constraint_plan::StorageFieldCarrier;
        let plan = self.program.numeric_constraint_plan.as_ref()?;
        if let Some(StorageOwner::Proof(StorageProducer::Fields { fields, children })) = self.evaluated_storage_producer(locals, expression)
            .as_ref().and_then(|producer| resolve_storage_owner(plan, StorageOwner::Proof(producer))) {
            let sources = plan.field_sources.get(fields)?;
            if matches!(&sources.carrier, StorageFieldCarrier::Sum { branch, .. } if branch == "잘됨") {
                if let Some((_, producer)) = children.iter().find(|(name, _)| name == "값") {
                    return Some(producer.as_ref().clone());
                }
                if let Some((node, _)) = sources.fields.get("값") {
                    if known_storage_producer(self.program, *node) { return Some(StorageProducer::Source(*node)); }
                }
            }
        }
        storage_success_kind(self.program, expression.id).map(|kind| {
            kind.drop_stack_safe();
            StorageProducer::Success { success: expression.id }
        })
    }

    pub(super) fn set_local_storage_producer(&mut self, name: &str, producer: Option<StorageProducer>) {
        let floor = self.local_body_scopes.last().map(|scope| scope.type_floor)
            .unwrap_or(self.binding_type_scopes.len().saturating_sub(1));
        if let Some(scope) = self.binding_type_scopes.get_mut(floor..).and_then(|scopes|
            scopes.iter_mut().rev().find(|scope| scope.contains_key(name))) {
            let allowed = scope.get(name).is_some_and(|(kind, _)| broad_storage_binding(self.program, kind));
            let producer = producer.filter(|_| allowed);
            if scope.producer(name) != producer.as_ref() { Rc::make_mut(scope).set_producer(name, producer); }
        }
    }

    pub(super) fn check_binding_type(&self, name: &str, value: &Value) -> Result<(), EvalError> {
        // A call may see its own locals and persistent root resources, never a
        // caller's local type just because the spelling is the same.
        if let Some((type_ref, optional)) = self.visible_binding_type(name) {
            if *optional && matches!(value, Value::None) {
                return Ok(());
            }
            if let Err(detail) = self.check_value_type(value, type_ref) {
                if matches!(type_ref, TypeRef::Named(kind) if self.exact_answer_may_alternate(kind, value)) {
                    return Ok(());
                }
                return Err(type_mismatch_error(name, &detail.expected, &detail.actual));
            }
        }
        Ok(())
    }

    /// `숫자로`, `지니` and others answer with a 바른수, a 나눔수 or a 정확수 that only the
    /// run decides, so a name that holds one answer may hold the next. A name whose
    /// kind the source tells is refused before the run and does not come here.
    pub(super) fn exact_answer_may_alternate(&self, expected: &str, value: &Value) -> bool {
        self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
            && matches!(expected, "수" | "나눔수" | "정확수")
            && match value {
                Value::Integer(_) | Value::Rational(_) => true,
                Value::Fixed64(number) => number.frac_part() == 0,
                Value::ExactNumber(number) => number.dim().is_dimensionless(),
                _ => false,
            }
    }

    pub(super) fn current_call_types(&self,name:&str)->bool {
        let floor=self.local_body_scopes.last().map(|scope|scope.type_floor)
            .unwrap_or(self.binding_type_scopes.len()-1);
        self.binding_type_scopes[floor..].iter().any(|scope|scope.contains_key(name))
    }

    pub(super) fn visible_binding_type(&self,name:&str)->Option<&(TypeRef,bool)> {
        let floor=self.local_body_scopes.last().map(|scope|scope.type_floor)
            .unwrap_or(self.binding_type_scopes.len()-1);
        self.binding_type_scopes[floor..].iter().rev().find_map(|scope|scope.get(name))
            .or_else(||self.binding_type_scopes.first().and_then(|scope|scope.get(name)))
    }

    pub(super) fn declare_const(&mut self, name: &str) {
        if let Some(scope) = self.const_scopes.last_mut() {
            Rc::make_mut(scope).insert(name.to_string());
        }
    }

    pub(super) fn is_const(&self, name: &str) -> bool {
        if self.local_body_scopes.is_empty() {
            return self.const_scopes.iter().rev().any(|scope|scope.contains(name));
        }
        let floor = self.local_body_scopes.last().map(|scope| scope.type_floor)
            .unwrap_or(self.binding_type_scopes.len() - 1);
        for index in (floor..self.binding_type_scopes.len()).rev() {
            if self.binding_type_scopes[index].contains_key(name) {
                return index.checked_sub(1).and_then(|i| self.const_scopes.get(i))
                    .is_some_and(|scope| scope.contains(name));
            }
        }
        self.const_scopes.first().is_some_and(|scope| scope.contains(name))
    }

    /// Only an explicitly unique rational expectation may issue exact decimal
    /// literals. Unsupported trees fall through to established evaluation;
    /// no evaluated Fixed64 is reverse-converted and no mixed-literal ban is
    /// introduced while that admission policy remains with SSOT/Owner.

    pub(super) fn eval_callable(
        &mut self,
        locals: &ValueBindings,
        callable: &Value,
        args: Vec<Value>,
        source_span: Option<SourceSpan>,
    ) -> Result<Value, EvalError> {
        match callable {
            Value::Lambda(lambda) => self.eval_lambda(lambda, &args),
            // RD-085: a definition is sealed from its written name; a text never finds one.
            Value::String(name) if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 =>
                Err(crate::function_call_graph::function_name_text_message(name).into()),
            Value::String(name) => {
                let func = name.trim_start_matches('#');
                self.eval_call(locals, func, args, source_span)
            }
            _ => Err("함수/씨앗 인자가 필요합니다".to_string().into()),
        }
    }

    pub(super) fn eval_lambda(&mut self, lambda: &LambdaValue, args: &[Value]) -> Result<Value, EvalError> {
        self.eval_lambda_with_producers(lambda, args, &[])
    }

    pub(super) fn eval_lambda_with_producers(&mut self, lambda: &LambdaValue, args: &[Value],
        producers: &[Option<StorageProducer>]) -> Result<Value, EvalError> {
        self.work_cost.borrow_mut().charge_dispatch()?;
        self.work_cost.borrow_mut().enter_call()?;
        let result = self.eval_lambda_after_dispatch_with_producers(lambda, args, producers);
        self.work_cost.borrow_mut().exit_call();
        result
    }

    pub(super) fn eval_lambda_after_dispatch(
        &mut self,
        lambda: &LambdaValue,
        args: &[Value],
    ) -> Result<Value, EvalError> {
        self.eval_lambda_after_dispatch_with_producers(lambda, args, &[])
    }

    fn eval_lambda_after_dispatch_with_producers(
        &mut self,
        lambda: &LambdaValue,
        args: &[Value],
        producers: &[Option<StorageProducer>],
    ) -> Result<Value, EvalError> {
        self.completed_storage_producer = None;
        if args.iter().any(Value::contains_source_read_ref) || lambda.captured.values().any(Value::contains_source_read_ref) {
            return Err(super::source_snapshot_calls::reference_escape());
        }
        if let Some(target)=&lambda.named_target {
            if target.source_identity()!=self.program.source_identity {
                return Err("다른 원문·의존 판본의 함수값은 적용할 수 없습니다".to_string().into());
            }
            // The existing checked piecewise owner validates source/definition/
            // pin/type and exact D membership before selecting one original row.
            let graph=if target.definition().body.is_some(){
                Some(self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.function_graphs.get(target.definition().id))
                    .ok_or_else(||EvalError::from("E_FUNCTION_CALL_SOURCE: 실제 이름 있는 함수의 원문 그래프가 없습니다".to_string()))?)
            }else{None};
            let previous=std::mem::replace(&mut self.active_function_graph,graph);
            let previous_sources=self.active_function_sources.replace(lambda.captured_sources.clone());
            let result=self.eval_seed_after_dispatch_with_producers(target.definition(),args.to_vec(),producers);
            self.active_function_graph=previous;self.active_function_sources=previous_sources;
            return result;
        }
        if let Some(target)=&lambda.anonymous_target {
            if target.source_identity()!=self.program.source_identity || target.body_id()!=lambda.body.id {
                return Err("다른 원문·판본의 익명 함수값은 적용할 수 없습니다".to_string().into());
            }
            if let ddonirang_lang::TypeRef::Function{params,..}=target.function_type() {
                if params.len()!=args.len(){return Err("함수 받는자리 수가 다릅니다".to_string().into());}
                for (arg,kind) in args.iter().zip(params){self.program.check_value_type(arg,kind).map_err(|_|EvalError::from("함수 입력씨가 다릅니다".to_string()))?;}
            }
        }
        let params = lambda_param_names(&lambda.param);
        if args.len() != params.len() {
            return Err(format!("씨앗 인자는 {}개여야 합니다", params.len()).into());
        }
        let mut locals = ValueBindings::from(lambda.captured.clone());
        for (param, arg) in params.iter().zip(args.iter()) {
            locals.insert(param.clone(), arg.clone());
        }
        let graph=if lambda.anonymous_target.is_some(){
            let graph=self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.function_graphs.get(lambda.body.id))
                .ok_or_else(||EvalError::from("E_FUNCTION_CALL_SOURCE: 실제 함수 원문 그래프가 없습니다".to_string()))?;
            if graph.root()!=lambda.body.id{return Err("E_FUNCTION_CALL_SOURCE: 함수 본문 그래프가 다릅니다".to_string().into());}
            Some(graph)
        }else{None};
        let previous=std::mem::replace(&mut self.active_function_graph,graph);
        let previous_sources=self.active_function_sources.replace(lambda.captured_sources.clone());
        let previous_scope = self.source_read_scope.take();
        let scoped = self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25;
        if scoped {
            self.enter_const_scope();
            let plan = self.program.numeric_constraint_plan.as_ref();
            for name in lambda.captured.keys() {
                let kind = plan.and_then(|plan| plan.lambda_capture_bindings.get(&lambda.body.id)
                    .and_then(|bindings| bindings.get(name)).and_then(|owner| plan.bindings.get(owner)))
                    .cloned().unwrap_or(TypeRef::Infer);
                self.declare_binding_type(name, &kind);
                self.set_local_storage_producer(name, lambda.captured_storage.get(name).cloned());
            }
            let parameter_types = lambda.anonymous_target.as_ref().and_then(|target| match target.function_type() {
                TypeRef::Function { params, .. } => Some(params.as_slice()),
                _ => None,
            });
            for (index, name) in params.iter().enumerate() {
                self.declare_binding_type(name, parameter_types.and_then(|types| types.get(index)).unwrap_or(&TypeRef::Infer));
                self.set_local_storage_producer(name, producers.get(index).cloned().flatten());
            }
        }
        let result=self.eval_expr(&mut locals, &lambda.body);
        let producer = if scoped && result.is_ok() { self.evaluated_storage_producer(&locals, &lambda.body) } else { None };
        if scoped { self.exit_const_scope(); }
        self.source_read_scope = previous_scope;
        self.active_function_graph=previous;self.active_function_sources=previous_sources;
        self.completed_storage_producer = None;
        let value=result?;
        if value.contains_source_read_ref() { return Err(super::source_snapshot_calls::reference_escape()); }
        if let Some(target)=&lambda.anonymous_target {
            if let ddonirang_lang::TypeRef::Function{result,..}=target.function_type(){self.program.check_value_type(&value,result).map_err(|_|EvalError::from("함수 결과씨가 다릅니다".to_string()))?;}
        }
        self.completed_storage_producer = producer.map(|producer| (lambda.body.id, producer));
        Ok(value)
    }

    pub(super) fn next_rng_u64(&mut self) -> u64 {
        let (state, value) = splitmix64_next(self.rng_state);
        self.rng_state = state;
        value
    }

    pub(super) fn next_rng_fixed64(&mut self) -> Fixed64 {
        let value = self.next_rng_u64();
        Fixed64::from_raw_i64((value & 0xFFFF_FFFF) as i64)
    }

    pub(super) fn canonicalize_stdlib_alias(name: &str) -> &str {
        ddonirang_lang::stdlib::canonicalize_stdlib_alias(name)
    }

    pub(super) fn charge_builtin_value_visits(
        &mut self,
        value: &Value,
        rule: BuiltinWorkCostRule,
    ) -> Result<(), EvalError> {
        match value {
            Value::String(text) if rule.visit_canonical_utf8_arguments => {
                self.work_cost
                    .borrow_mut()
                    .charge_canonical_utf8_bytes(text)?;
            }
            Value::Regex(regex) if rule.visit_canonical_utf8_arguments => {
                let mut meter = self.work_cost.borrow_mut();
                meter.charge_canonical_utf8_bytes(&regex.pattern)?;
                meter.charge_canonical_utf8_bytes(&regex.flags)?;
            }
            Value::Template(template) if rule.visit_canonical_utf8_arguments => {
                self.work_cost
                    .borrow_mut()
                    .charge_canonical_utf8_bytes(&template.raw)?;
            }
            Value::List(items) if rule.visit_collection_arguments => {
                self.work_cost
                    .borrow_mut()
                    .charge_element_visits(items.len())?;
                for item in items {
                    self.charge_builtin_value_visits(item, rule)?;
                }
            }
            Value::Set(items) if rule.visit_collection_arguments => {
                self.work_cost
                    .borrow_mut()
                    .charge_element_visits(items.len())?;
                for item in items.values() {
                    self.charge_builtin_value_visits(item, rule)?;
                }
            }
            Value::Map(entries) if rule.visit_collection_arguments => {
                self.work_cost
                    .borrow_mut()
                    .charge_element_visits(entries.len())?;
                for entry in entries.values() {
                    self.charge_builtin_value_visits(&entry.key, rule)?;
                    self.charge_builtin_value_visits(&entry.value, rule)?;
                }
            }
            Value::Pack(fields) | Value::Record { fields, .. } => {
                for value in fields.values() {
                    self.charge_builtin_value_visits(value, rule)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Meter owned values walked by a clone or a canonical comparison.
    /// Use the same iterative traversal on both hosts, including deep values.
    pub(super) fn charge_value_walk<'b>(
        &self,
        values: impl IntoIterator<Item = &'b Value>,
    ) -> Result<(), EvalError> {
        let mut pending: Vec<&Value> = values.into_iter().collect();
        let mut meter = self.work_cost.borrow_mut();
        while let Some(value) = pending.pop() {
            meter.charge_element_visits(1)?;
            match value {
                Value::List(items) | Value::Tuple(items) => pending.extend(items.iter().rev()),
                Value::Set(items) | Value::Pack(items) | Value::Record { fields: items, .. } => {
                    for (name, item) in items.iter().rev() {
                        meter.charge_canonical_utf8_bytes(name)?;
                        pending.push(item);
                    }
                }
                Value::Map(entries) => {
                    for (name, entry) in entries.iter().rev() {
                        meter.charge_canonical_utf8_bytes(name)?;
                        pending.push(&entry.value);
                        pending.push(&entry.key);
                    }
                }
                Value::Tensor(tensor) => meter.charge_element_visits(tensor.elements().len())?,
                Value::String(text) => meter.charge_canonical_utf8_bytes(text)?,
                Value::Bytes(bytes) => meter.charge_element_visits(bytes.as_slice().len())?,
                Value::Formula(formula) => meter.charge_canonical_utf8_bytes(&formula.raw)?,
                Value::Template(template) => meter.charge_canonical_utf8_bytes(&template.raw)?,
                Value::Regex(regex) => {
                    meter.charge_canonical_utf8_bytes(&regex.pattern)?;
                    meter.charge_canonical_utf8_bytes(&regex.flags)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// RD-071 gives 수식 no equality, so it is neither a 짝맞춤 key nor a 모음
    /// item. Its text would tell `x + 1` from `1 + x` without a word.
    pub(super) fn refuse_formula_key(key: &Value) -> Result<(), EvalError> {
        let mut pending = vec![key];
        while let Some(value) = pending.pop() {
            match value {
                Value::Formula(_) => return Err("E_VALUE_EQUALITY_UNSUPPORTED: 수식은 짝맞춤의 열쇠나 모음의 원소로 쓸 수 없습니다. 수식의 이름을 글로 적어 열쇠로 쓰고, 수식은 값에 담으세요".to_string().into()),
                Value::List(items) | Value::Tuple(items) => pending.extend(items),
                Value::Set(items) | Value::Pack(items) | Value::Record { fields: items, .. } => pending.extend(items.values()),
                Value::Map(entries) => pending.extend(entries.values().flat_map(|entry| [&entry.key, &entry.value])),
                Value::SumBranch { payload, .. } => pending.extend(payload.iter().map(|(_, item)| item)),
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn metered_map_key(&self, key: &Value) -> Result<String, EvalError> {
        Self::refuse_formula_key(key)?;
        let canonical = map_key_canon(key);
        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(&canonical)?;
        Ok(canonical)
    }

    /// The stored key for `key`. `6/3 == 2`, so an entry written under one form
    /// of a number is found by its other forms. The stored text never changes.
    pub(super) fn metered_stored_key(&self, entries: &BTreeMap<String, MapEntry>, key: &Value) -> Result<String, EvalError> {
        let canonical = self.metered_map_key(key)?;
        if entries.contains_key(&canonical) { return Ok(canonical); }
        Ok(self.same_number_key(entries, key, |entry| &entry.key, map_key_canon)?.unwrap_or(canonical))
    }

    /// The stored key a proof names. The evaluation itself charges the lookup,
    /// so only the search for another form is charged here.
    pub(super) fn stored_key_name(&self, entries: &BTreeMap<String, MapEntry>, key: &Value) -> Option<String> {
        let canonical = map_key_canon(key);
        if entries.contains_key(&canonical) { return Some(canonical); }
        self.same_number_key(entries, key, |entry| &entry.key, map_key_canon).ok()?
    }

    /// Looks for the same exact number under its few other stored forms. A
    /// collection holding numbers is compared with each stored key instead.
    pub(super) fn same_number_key<T>(&self, entries: &BTreeMap<String, T>, key: &Value, stored: fn(&T) -> &Value,
        text: fn(&Value) -> String) -> Result<Option<String>, EvalError> {
        use ddonirang_core::exact_number::RuntimeExactNumber;
        use ddonirang_core::exact_statistics::ExactNumber;
        if entries.is_empty() { return Ok(None); }
        if holds_key_number(key) {
            for (name, entry) in entries {
                if self.same_collection_key(key, stored(entry), text, 0)? { return Ok(Some(name.clone())); }
            }
            return Ok(None);
        }
        let Some(exact) = exact_key_number(key) else { return Ok(None); };
        let mut forms = vec![make_rational_pack_from_big_rational(&exact)];
        if exact.is_integer() { forms.push(make_integer_value(exact.numer())); }
        if let Ok(number) = RuntimeExactNumber::from_quantity(ExactNumber::from_rational(exact), UnitDim::NONE, 64 * 1024 * 1024) {
            forms.push(Value::ExactNumber(Arc::new(number)));
        }
        for form in &forms {
            let form = text(form);
            if entries.contains_key(&form) {
                self.work_cost.borrow_mut().charge_canonical_utf8_bytes(&form)?;
                return Ok(Some(form));
            }
        }
        Ok(None)
    }

    /// `same_number_key` for a caller that looks up many keys in `entries`. The
    /// caller stores a key that is not found, so the index already names it.
    pub(super) fn indexed_number_key<T>(&self, index: &mut NumberKeyIndex, entries: &BTreeMap<String, T>, key: &Value,
        stored: fn(&T) -> &Value, text: fn(&Value) -> String) -> Result<Option<String>, EvalError> {
        if !holds_key_number(key) { return self.same_number_key(entries, key, stored, text); }
        let group_of = |value: &Value| -> Result<u64, EvalError> {
            let (group, visits) = number_key_group(value, text);
            self.work_cost.borrow_mut().charge_element_visits(visits)?;
            Ok(group)
        };
        if index.0.is_none() {
            let mut groups: BTreeMap<u64, Vec<String>> = BTreeMap::new();
            for (name, entry) in entries {
                let value = stored(entry);
                if holds_key_number(value) { groups.entry(group_of(value)?).or_default().push(name.clone()); }
            }
            index.0 = Some(groups);
        }
        let names = index.0.get_or_insert_with(BTreeMap::new).entry(group_of(key)?).or_default();
        for name in names.iter() {
            if let Some(entry) = entries.get(name) {
                if self.same_collection_key(key, stored(entry), text, 0)? { return Ok(Some(name.clone())); }
            }
        }
        names.push(text(key));
        Ok(None)
    }

    /// Whether two collections hold the same numbers in the same places. Every
    /// other leaf, 셈수 and units included, must have the same stored text.
    fn same_collection_key(&self, left: &Value, right: &Value, text: fn(&Value) -> String, depth: usize) -> Result<bool, EvalError> {
        // Only a 모음 or 짝맞춤 inside another one recurses.
        const MAX_NESTED_UNORDERED: usize = 64;
        let mut pending = vec![(left, right)];
        while let Some((left, right)) = pending.pop() {
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            match (left, right) {
                (Value::Integer(left), Value::Integer(right)) => if left.integer() != right.integer() { return Ok(false); },
                (Value::String(left), Value::String(right)) => if left != right { return Ok(false); },
                (Value::List(left), Value::List(right)) | (Value::Tuple(left), Value::Tuple(right)) => {
                    if left.len() != right.len() { return Ok(false); }
                    pending.extend(left.iter().zip(right).rev());
                }
                (Value::Pack(left), Value::Pack(right)) => {
                    if !left.keys().eq(right.keys()) { return Ok(false); }
                    pending.extend(left.values().zip(right.values()).rev());
                }
                (Value::Record { field_types: left_types, fields: left }, Value::Record { field_types: right_types, fields: right }) => {
                    if left_types != right_types || !left.keys().eq(right.keys()) { return Ok(false); }
                    pending.extend(left.values().zip(right.values()).rev());
                }
                (Value::SumBranch { owner: left_owner, branch: left_branch, payload: left },
                    Value::SumBranch { owner: right_owner, branch: right_branch, payload: right }) => {
                    if left_owner != right_owner || left_branch != right_branch || left.len() != right.len() { return Ok(false); }
                    for ((left_pin, left), (right_pin, right)) in left.iter().zip(right.iter()) {
                        if left_pin != right_pin { return Ok(false); }
                        pending.push((left, right));
                    }
                }
                (Value::Set(left), Value::Set(right)) if depth < MAX_NESTED_UNORDERED => {
                    if left.len() != right.len() { return Ok(false); }
                    for item in left.values() {
                        let mut found = false;
                        for other in right.values() {
                            if self.same_collection_key(item, other, text, depth + 1)? { found = true; break; }
                        }
                        if !found { return Ok(false); }
                    }
                }
                (Value::Map(left), Value::Map(right)) if depth < MAX_NESTED_UNORDERED => {
                    if left.len() != right.len() { return Ok(false); }
                    for entry in left.values() {
                        let mut found = None;
                        for other in right.values() {
                            if self.same_collection_key(&entry.key, &other.key, text, depth + 1)? { found = Some(other); break; }
                        }
                        let Some(other) = found else { return Ok(false); };
                        pending.push((&entry.value, &other.value));
                    }
                }
                _ => match (exact_key_number(left), exact_key_number(right)) {
                    (Some(left), Some(right)) => if left != right { return Ok(false); },
                    (None, None) => if text(left) != text(right) { return Ok(false); },
                    _ => return Ok(false),
                },
            }
        }
        Ok(true)
    }

    /// Pairs the entries of two collections whose keys are the same numbers in
    /// different forms. `None` leaves the ordinary comparison to decide.
    fn same_number_entries<'v, T>(&self, left: &'v BTreeMap<String, T>, right: &'v BTreeMap<String, T>,
        key: fn(&T) -> &Value, text: fn(&Value) -> String) -> Result<Option<Vec<(&'v T, &'v T)>>, EvalError> {
        if left.len() != right.len() || left.keys().eq(right.keys()) { return Ok(None); }
        let mut pairs = Vec::new();
        let mut index = NumberKeyIndex::default();
        for (name, entry) in left {
            let found = match right.get(name) {
                Some(other) => other,
                None => match self.indexed_number_key(&mut index, right, key(entry), key, text)? {
                    Some(name) => &right[&name],
                    None => return Ok(None),
                },
            };
            pairs.push((entry, found));
        }
        Ok(Some(pairs))
    }

    /// The order `<` gives two sort keys. Text keeps its own order, and numbers
    /// that `<` cannot compare are refused instead of being sorted as text.
    pub(super) fn sort_key_order(&self, left: &Value, right: &Value) -> Result<std::cmp::Ordering, EvalError> {
        use std::cmp::Ordering;
        enum Job<'v> { Pair(&'v Value, &'v Value), Length(Ordering) }
        let plain = |value: &Value| matches!(value, Value::Fixed64(_) | Value::Unit(_));
        let number = value_rank(&Value::Fixed64(Fixed64::ZERO));
        let mut pending = vec![Job::Pair(left, right)];
        while let Some(job) = pending.pop() {
            let (left, right) = match job {
                Job::Pair(left, right) => (left, right),
                Job::Length(Ordering::Equal) => continue,
                Job::Length(order) => return Ok(order),
            };
            let order = match (left, right) {
                (Value::List(a), Value::List(b)) | (Value::Tuple(a), Value::Tuple(b)) => {
                    pending.push(Job::Length(a.len().cmp(&b.len())));
                    let shared = a.len().min(b.len());
                    pending.extend(a[..shared].iter().zip(&b[..shared]).rev().map(|(a, b)| Job::Pair(a, b)));
                    continue;
                }
                (Value::Unit(a), Value::Unit(b)) if a.dim != b.dim =>
                    return Err(unit_error(UnitError::DimensionMismatch { left: a.dim, right: b.dim })),
                _ if value_rank(left) != number || value_rank(right) != number || (plain(left) && plain(right)) => value_cmp(left, right),
                (Value::Binary64(a), Value::Binary64(b)) => self.binary64_order(*a, *b)?,
                (Value::ExactNumber(_) | Value::ExactUnit(_), _) | (_, Value::ExactNumber(_) | Value::ExactUnit(_)) => {
                    let holds = |op: &str| Ok::<_, EvalError>(matches!(self.eval_exact_numeric_infix(op, left, right)?, Value::Bool(true)));
                    if holds("<")? { Ordering::Less } else if holds("==")? { Ordering::Equal } else { Ordering::Greater }
                }
                _ => match (exact_numeric_from_value(left)?, exact_numeric_from_value(right)?) {
                    (Some(a), Some(b)) => { self.charge_big_number_parts(&[left, right])?; exact_cmp(&a, &b) }
                    _ => return Err("E_TYPE_MISMATCH: 정렬할 기준은 같은 씨의 수로 맞춰 주세요. 셈수와 다른 수는 함께 놓을 수 없습니다".to_string().into()),
                },
            };
            if order.is_ne() { return Ok(order); }
        }
        Ok(Ordering::Equal)
    }

    pub(super) fn charge_map_entry_copies(
        &self,
        entries: &BTreeMap<String, MapEntry>,
    ) -> Result<(), EvalError> {
        {
            let mut meter = self.work_cost.borrow_mut();
            for name in entries.keys() {
                meter.charge_canonical_utf8_bytes(name)?;
            }
        }
        self.charge_value_walk(entries.values().flat_map(|entry| [&entry.key, &entry.value]))
    }

    pub(super) fn checked_optional_map_get(
        &self,
        map: &BTreeMap<String, MapEntry>,
        key: &Value,
    ) -> Result<Value, EvalError> {
        let canonical = self.metered_stored_key(map, key)?;
        match map.get(&canonical) {
            Some(entry) if matches!(entry.value, Value::None) => Err(
                "E_RUNTIME_NESTED_OPTIONAL_UNSUPPORTED: 저장된 없음과 없는 열쇠를 구별하는 선택값은 아직 지원하지 않습니다".to_string().into(),
            ),
            Some(entry) => {
                self.charge_value_walk([&entry.value])?;
                Ok(entry.value.clone())
            }
            None => Ok(Value::None),
        }
    }

    pub(super) fn charge_big_number_parts(&self, values: &[&Value]) -> Result<(), EvalError> {
        let mut parts = Vec::<BigInt>::new();
        let mut refs = Vec::<&BigInt>::new();
        for value in values {
            if let Value::Integer(integer) = value {
                refs.push(integer.integer());
            } else if let Value::Rational(rational) = value {
                let ratio = rational.ratio();
                refs.push(ratio.numer());
                if !ratio.is_integer() { refs.push(ratio.denom()); }
            } else if let Some(exact) = exact_numeric_from_value(value)? {
                let integer = exact.value.is_integer();
                let (numerator, denominator) = exact.value.into_raw();
                parts.push(numerator);
                if !integer {
                    parts.push(denominator);
                }
            } else if let Value::String(text) = value {
                if let Ok(integer) = parse_bigint_text(text, "WorkCostV1 operand") {
                    parts.push(integer);
                }
            }
        }
        refs.extend(parts.iter());
        self.work_cost
            .borrow_mut()
            .charge_bigint_rational_primitive(&refs, &[])?;
        Ok(())
    }

    pub(super) fn eval_exact_numeric_infix_metered(
        &self,
        op: &str,
        left: &Value,
        right: &Value,
    ) -> Result<Option<Value>, EvalError> {
        if !is_exact_numeric_family_value(left) && !is_exact_numeric_family_value(right) {
            return Ok(None);
        }
        self.charge_big_number_parts(&[left, right])?;
        let result = eval_exact_numeric_infix(op, left, right)?;
        if let Some(value) = &result {
            self.charge_big_number_parts(&[value])?;
        }
        Ok(result)
    }

    pub(super) fn eval_exact_numeric_compare_infix_metered(
        &self,
        op: &str,
        left: &Value,
        right: &Value,
    ) -> Result<Option<bool>, EvalError> {
        if !is_exact_numeric_family_value(left) && !is_exact_numeric_family_value(right) {
            return Ok(None);
        }
        self.charge_big_number_parts(&[left, right])?;
        eval_exact_numeric_compare_infix(op, left, right)
    }

    pub(super) fn resolve_ordinary_callable_overload(
        &self,
        func: &str,
        args: &[Value],
    ) -> Result<Option<SeedDef>, EvalError> {
        let Some(candidates) = self.program.ordinary_overloads.get(func) else {
            return Ok(None);
        };
        if candidates.len() <= 1 {
            return Ok(None);
        }

        let mut matching = candidates
            .iter()
            .filter(|seed| {
                seed.params.len() == args.len()
                    && seed
                        .params
                        .iter()
                        .zip(args)
                        .all(|(param, value)| self.program.check_value_type(value, &param.type_ref).is_ok())
            })
            .cloned()
            .collect::<Vec<_>>();
        matching.sort_by_key(ddonirang_lang::ordinary_callable_input_signature);
        match matching.len() {
            1 => Ok(matching.pop()),
            0 => {
                let mut expected = candidates
                    .iter()
                    .map(ddonirang_lang::ordinary_callable_input_signature)
                    .collect::<Vec<_>>();
                expected.sort();
                Err(format!(
                    "E_ORDINARY_CALLABLE_NO_MATCH: effective_set={} candidates={}",
                    func,
                    expected.join("|")
                )
                .into())
            }
            _ => Err(format!(
                "E_ORDINARY_CALLABLE_AMBIGUOUS: effective_set={} candidates={}",
                func,
                matching
                    .iter()
                    .map(ddonirang_lang::ordinary_callable_input_signature)
                    .collect::<Vec<_>>()
                    .join("|")
            )
            .into()),
        }
    }

    pub(super) fn resource_backed_caller_names(&self, locals: &ValueBindings) -> Vec<String> {
        let caller_params = self
            .current_seed_name
            .as_ref()
            .and_then(|name| self.program.functions.get(name))
            .map(|seed| {
                seed.params
                    .iter()
                    .map(|param| param.pin_name.as_str())
                    .collect::<HashSet<_>>()
            })
            .unwrap_or_default();
        locals
            .iter()
            .filter(|(name, value)| {
                // An equal value does not make a lexical name a world value.
                !caller_params.contains(name.as_str())
                    && !self.current_call_binds(name)
                    && !self.sum_pattern_bindings.contains(*name)
                    && self.resources.get(*name) == Some(*value)
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub(super) fn refresh_caller_resource_bindings(
        &self,
        locals: &mut ValueBindings,
        names: &[String],
    ) {
        for name in names {
            if let Some(value) = self.resources.get(name) {
                locals.insert(name.clone(), value.clone());
            }
        }
    }

    pub(super) fn eval_collection_search_equality(&self, left: &Value, right: &Value) -> Result<bool, EvalError> {
        // The caller already charges each candidate visit. Preserve existing
        // scalar search semantics/cost; composite values use RD-071 equality
        // and meter their additional traversal through the same Rust owner.
        let scalar = |value: &Value| matches!(value,
            Value::None | Value::Bool(_) | Value::Fixed64(_) | Value::Unit(_) | Value::String(_));
        if (scalar(left) && scalar(right)) || matches!((left, right),
            (Value::Binary64(_), Value::Binary64(_)) | (Value::ExactUnit(_), Value::ExactUnit(_))) {
            return Ok(values_equal(left, right));
        }
        self.eval_exact_value_equality(left, right)
    }

    pub(super) fn validate_exact_comparison_value(&self, value: &Value, operand: &str) -> Result<(), EvalError> {
        // RD-071: even an unequal earlier item cannot hide an incomparable
        // nested value. Paths are diagnostic-only, never semantic identities.
        enum Segment<'a> {
            Index(usize),
            Set(usize),
            MapKey(usize),
            MapValue(usize),
            Field(&'a str),
        }
        let mut pending = vec![(value, None)];
        // Keep structural paths without formatting every successful comparison.
        // Work charging and traversal order are unchanged; text is needed only
        // when an unsupported value actually produces a diagnostic.
        let mut paths: Vec<(Option<usize>, Segment<'_>)> = Vec::new();
        while let Some((value, parent)) = pending.pop() {
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            let mut push = |child, segment| {
                let next = paths.len();
                paths.push((parent, segment));
                pending.push((child, Some(next)));
            };
            match value {
                Value::List(items) | Value::Tuple(items) => {
                    for (index, item) in items.iter().enumerate().rev() {
                        push(item, Segment::Index(index));
                    }
                }
                Value::Set(items) => {
                    for (index, item) in items.values().enumerate().rev() {
                        push(item, Segment::Set(index));
                    }
                }
                Value::Map(entries) => {
                    for (index, entry) in entries.values().enumerate().rev() {
                        push(&entry.value, Segment::MapValue(index));
                        push(&entry.key, Segment::MapKey(index));
                    }
                }
                Value::Pack(fields) => {
                    for (name, field) in fields.iter().rev() {
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(name)?;
                        push(field, Segment::Field(name));
                    }
                }
                Value::BogaeRelation(_) | Value::BogaeComposition(_) => {
                    return Err("보개관계 정체 해소 전에는 관계를 비교할 수 없습니다".to_string().into());
                }
                Value::Scene(_) | Value::SpaceScene(_) | Value::SceneElement(_) | Value::View(ddonirang_lang::runtime::ViewValue::Scene(_) | ddonirang_lang::runtime::ViewValue::SpaceScene(_)) => {
                    return Err("E_SCENE_OPERATION_UNSUPPORTED: 장면 값의 비교·열쇠 사용은 아직 지원하지 않습니다".to_string().into());
                }
                Value::View(view) if matches!(view.without_time(), ddonirang_lang::runtime::ViewValue::Scene(_) | ddonirang_lang::runtime::ViewValue::SpaceScene(_)) => {
                    return Err("E_SCENE_OPERATION_UNSUPPORTED: 장면 값의 비교·열쇠 사용은 아직 지원하지 않습니다".to_string().into());
                }
                Value::Lambda(_) | Value::ResourceHandle(_) | Value::StateMachine(_) | Value::Formula(_) => {
                    let mut segments = Vec::new();
                    let mut cursor = parent;
                    while let Some(index) = cursor {
                        segments.push(match &paths[index].1 {
                            Segment::Index(index) => format!("[{index}]"),
                            Segment::Set(index) => format!("[모음:{index}]"),
                            Segment::MapKey(index) => format!("[짝:{index}].열쇠"),
                            Segment::MapValue(index) => format!("[짝:{index}].값"),
                            // F5-GA[FIELD-JSON-STRING]: name은 UTF-8 &str이며 사용자 Serialize나 파일 writer가 아니다.
                            Segment::Field(name) => format!("[{}]", serde_json::to_string(name).unwrap()),
                        });
                        cursor = paths[index].0;
                    }
                    segments.reverse();
                    return Err(format!("E_VALUE_EQUALITY_UNSUPPORTED: {operand}${}의 값은 기본 동등성 비교를 지원하지 않습니다", segments.concat()).into());
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// 셈수, 단위 있는 수 and 정확수 inside a collection answer exactly as the
    /// same two values do on their own. `None` leaves every other pair alone.
    fn nested_number_equality(&self, left: &Value, right: &Value) -> Result<Option<bool>, EvalError> {
        let number = |value: &Value| matches!(value, Value::Fixed64(_) | Value::Unit(_) | Value::Integer(_)
            | Value::Rational(_) | Value::ExactUnit(_) | Value::Binary64(_) | Value::ExactNumber(_));
        if !number(left) || !number(right) { return Ok(None); }
        match (left, right) {
            (Value::ExactNumber(_), _) | (_, Value::ExactNumber(_)) =>
                Ok(Some(matches!(self.eval_exact_numeric_infix("==", left, right)?, Value::Bool(true)))),
            (Value::Binary64(left), Value::Binary64(right)) => Ok(Some(self.binary64_order(*left, *right)?.is_eq())),
            (Value::ExactUnit(left), Value::ExactUnit(right)) => {
                self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                    &[left.magnitude().numer(), left.magnitude().denom(),
                      right.magnitude().numer(), right.magnitude().denom()], &[],
                )?;
                Ok(Some(left.compare(right).map_err(super::numeric_analysis::exact_unit_error)?.is_eq()))
            }
            (Value::Binary64(_) | Value::ExactUnit(_), _) | (_, Value::Binary64(_) | Value::ExactUnit(_)) =>
                Err("E_NUMERIC_COMPARISON_TYPE_MISMATCH: 차림이나 묶음 안에 씨가 다른 수가 있어 견줄 수 없습니다. 두 쪽을 같은 수의 씨로 맞춰 주세요. 셈수로 맞추려면 값 뒤에 셈수로를 붙입니다".to_string().into()),
            _ => Ok(None),
        }
    }

    pub(super) fn eval_exact_value_equality(&self, left: &Value, right: &Value) -> Result<bool, EvalError> {
        self.validate_exact_comparison_value(left, "왼쪽")?;
        self.validate_exact_comparison_value(right, "오른쪽")?;
        let mut pending = vec![(left, right)];
        while let Some((left, right)) = pending.pop() {
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            if let Some(equal) = self.eval_exact_numeric_compare_infix_metered("==", left, right)? {
                if !equal { return Ok(false); }
                continue;
            }
            if let Some(equal) = self.nested_number_equality(left, right)? {
                if !equal { return Ok(false); }
                continue;
            }
            if let (Some(left), Some(right)) = (numeric_value(left), numeric_value(right)) {
                if left.dim != right.dim {
                    return Err(unit_error(UnitError::DimensionMismatch { left: left.dim, right: right.dim }));
                }
                if left.value.raw_i64() != right.value.raw_i64() { return Ok(false); }
                continue;
            }
            // The same numbers were matched by value, so only map values remain.
            match (left, right) {
                (Value::Set(left), Value::Set(right)) if self.same_number_entries(left, right, |item| item, value_canon)?.is_some() => continue,
                (Value::Map(left), Value::Map(right)) => if let Some(pairs) = self.same_number_entries(left, right, |entry| &entry.key, map_key_canon)? {
                    pending.extend(pairs.into_iter().rev().map(|(left, right)| (&left.value, &right.value)));
                    continue;
                },
                _ => {}
            }
            match (left, right) {
                (Value::Record { field_types: left_types, fields: left }, Value::Record { field_types: right_types, fields: right })
                    if left_types == right_types && left.keys().eq(right.keys()) =>
                    pending.extend(left.values().zip(right.values()).rev()),
                (Value::List(left), Value::List(right)) | (Value::Tuple(left), Value::Tuple(right)) => {
                    if left.len() != right.len() { return Ok(false); }
                    pending.extend(left.iter().zip(right).rev());
                }
                (Value::Pack(left), Value::Pack(right)) | (Value::Set(left), Value::Set(right)) => {
                    if left.len() != right.len() { return Ok(false); }
                    for ((left_key, left_value), (right_key, right_value)) in left.iter().zip(right).rev() {
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(left_key)?;
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(right_key)?;
                        if left_key != right_key { return Ok(false); }
                        pending.push((left_value, right_value));
                    }
                }
                (Value::Map(left), Value::Map(right)) => {
                    if left.len() != right.len() { return Ok(false); }
                    for ((left_key, left_entry), (right_key, right_entry)) in left.iter().zip(right).rev() {
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(left_key)?;
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(right_key)?;
                        if left_key != right_key { return Ok(false); }
                        pending.push((&left_entry.value, &right_entry.value));
                        pending.push((&left_entry.key, &right_entry.key));
                    }
                }
                (Value::String(left), Value::String(right)) => {
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(left)?;
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(right)?;
                    if left != right { return Ok(false); }
                }
                _ if values_equal(left, right) => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    /// 이은 글을 담을 메모리를 먼저 잡는다. host 메모리가 모자라면 되풀이하기와
    /// 같은 이름 붙은 실패로 끝내고 엔진을 멈추지 않는다.
    pub(super) fn concat_text(&self, left: &str, right: &str) -> Result<Value, EvalError> {
        self.reserved_text(left, right, "text_concat_capacity").map(Value::String)
    }

    /// 글의 복사도 이은 글과 같은 메모리 검사를 거친다. 다른 값은 그대로 복사한다.
    pub(super) fn copy_value(&self, value: &Value) -> Result<Value, EvalError> {
        match value {
            Value::String(text) => self.reserved_text(text, "", "text_copy_capacity").map(Value::String),
            _ => Ok(value.clone()),
        }
    }

    fn reserved_text(&self, left: &str, right: &str, fact: &'static str) -> Result<String, EvalError> {
        let host_capacity_error = || self.work_cost.borrow().host_preflight_rejected(fact);
        let bytes = left.len().checked_add(right.len()).ok_or_else(host_capacity_error)?;
        let mut output = String::new();
        output.try_reserve_exact(bytes).map_err(|_| host_capacity_error())?;
        output.push_str(left);
        output.push_str(right);
        Ok(output)
    }

    pub(super) fn eval_infix(&self, op: &str, left: Value, right: Value) -> Result<Value, EvalError> {
        super::role_evidence::infix(op, &left, &right);
        match op {
            "relation_eq" | "=:=" => {
                let Value::Formula(left_formula) = &left else {
                    return Err("방정식 관계의 왼쪽은 수식값이어야 합니다"
                        .to_string()
                        .into());
                };
                let Value::Formula(right_formula) = &right else {
                    return Err("방정식 관계의 오른쪽은 수식값이어야 합니다"
                        .to_string()
                        .into());
                };
                Ok(make_relation_pack(left_formula.clone(), right_formula.clone()))
            }
            "+" => {
                if let (Value::String(left), Value::String(right)) = (&left, &right) {
                    return self.concat_text(left, right);
                }
                if let Some(exact) = self.eval_exact_numeric_infix_metered(op, &left, &right)? {
                    return Ok(exact);
                }
                let l = unit_value_from_value(&left).map_err(|_| {
                    type_mismatch_error(
                        "더하기 왼쪽 피연산자",
                        "수",
                        &root_binding_type_key(&left),
                    )
                })?;
                let r = unit_value_from_value(&right).map_err(|_| {
                    type_mismatch_error(
                        "더하기 오른쪽 피연산자",
                        "수",
                        &root_binding_type_key(&right),
                    )
                })?;
                let sum = checked_unit_add(l, r)?;
                Ok(unit_value_to_value(sum))
            }
            "-" => {
                if let Some(exact) = self.eval_exact_numeric_infix_metered(op, &left, &right)? {
                    return Ok(exact);
                }
                let l = unit_value_from_value(&left)?;
                let r = unit_value_from_value(&right)?;
                let diff = checked_unit_sub(l, r)?;
                Ok(unit_value_to_value(diff))
            }
            "*" => {
                if let Some(exact) = self.eval_exact_numeric_infix_metered(op, &left, &right)? {
                    return Ok(exact);
                }
                let l = unit_value_from_value(&left)?;
                let r = unit_value_from_value(&right)?;
                Ok(unit_value_to_value(checked_unit_mul(l, r)?))
            }
            "/" => {
                if let Some(exact) = self.eval_exact_numeric_infix_metered(op, &left, &right)? {
                    return Ok(exact);
                }
                let l = unit_value_from_value(&left)?;
                let r = unit_value_from_value(&right)?;
                let div = checked_unit_div(l, r)?;
                Ok(unit_value_to_value(div))
            }
            "%" => {
                if let Some(exact) = self.eval_exact_numeric_infix_metered(op, &left, &right)? {
                    return Ok(exact);
                }
                let l = unit_value_from_value(&left)?;
                let r = unit_value_from_value(&right)?;
                if l.dim != r.dim {
                    return Err(unit_error(UnitError::DimensionMismatch {
                        left: l.dim,
                        right: r.dim,
                    }));
                }
                if r.value.raw_i64() == 0 {
                    return Err(unit_error(UnitError::DivisionByZero));
                }
                // MIN % -1도 기존 수식 경로와 같은 산술 넘침으로 거부한다.
                // 0 나눗셈의 기존 원인은 위 검사에서 그대로 유지한다.
                let raw = l.value.raw_i64().checked_rem(r.value.raw_i64())
                    .ok_or(ddonirang_core::ArithmeticFaultKind::Overflow)?;
                Ok(unit_value_to_value(UnitValue {
                    value: Fixed64::from_raw_i64(raw),
                    dim: l.dim,
                }))
            }
            "==" | "!=" => {
                let eq = self.eval_exact_value_equality(&left, &right)?;
                Ok(Value::Bool(if op == "==" { eq } else { !eq }))
            }
            "<" | "<=" | ">" | ">=" => {
                if let Some(cmp) =
                    self.eval_exact_numeric_compare_infix_metered(op, &left, &right)?
                {
                    return Ok(Value::Bool(cmp));
                }
                let l = unit_value_from_value(&left)?;
                let r = unit_value_from_value(&right)?;
                if l.dim != r.dim {
                    return Err(unit_error(UnitError::DimensionMismatch {
                        left: l.dim,
                        right: r.dim,
                    }));
                }
                let cmp = match op {
                    "<" => l.value < r.value,
                    "<=" => l.value <= r.value,
                    ">" => l.value > r.value,
                    ">=" => l.value >= r.value,
                    _ => false,
                };
                Ok(Value::Bool(cmp))
            }
            "&&" | "그리고" => {
                let l = is_truthy(&left)?;
                let r = is_truthy(&right)?;
                Ok(Value::Bool(l && r))
            }
            "||" | "또는" => {
                let l = is_truthy(&left)?;
                let r = is_truthy(&right)?;
                Ok(Value::Bool(l || r))
            }
            _ => Err(format!("지원하지 않는 연산자: {}", op).into()),
        }
    }

    pub(super) fn emit_unit_mismatch(
        &mut self,
        left: UnitDim,
        right: UnitDim,
        target: Option<String>,
        source_span: Option<SourceSpan>,
        expr: Option<ExprTrace>,
    ) {
        self.emit_arith_fault(
            ArithmeticFaultKind::DimensionMismatch { left, right },
            target,
            source_span,
            expr,
        );
    }

    pub(super) fn emit_arith_fault(
        &mut self,
        kind: ArithmeticFaultKind,
        target: Option<String>,
        source_span: Option<SourceSpan>,
        expr: Option<ExprTrace>,
    ) {
        let location = match kind {
            ArithmeticFaultKind::DimensionMismatch { .. } => "ddn:unit_mismatch",
            ArithmeticFaultKind::DivByZero => "ddn:div0",
            ArithmeticFaultKind::Overflow => "ddn:overflow",
        };
        let ctx = FaultContext {
            tick_id: self.tick_id,
            location,
            source_span,
            expr,
        };
        self.patch_ops.push(PatchOp::EmitSignal {
            signal: Signal::ArithmeticFault { ctx, kind },
            targets: target.map(|label| vec![label]).unwrap_or_default(),
        });
    }

    pub(super) fn emit_contract_violation(
        &mut self,
        kind: ddonirang_lang::ContractKind,
        mode: ddonirang_lang::ContractMode,
        condition: &Expr,
        message: String,
    ) {
        let (reason, sub_reason, contract_kind, tag) = match kind {
            ddonirang_lang::ContractKind::Pre => {
                ("CONTRACT_PRE", "PRE_VIOLATION", "pre", "contract:pre")
            }
            ddonirang_lang::ContractKind::Post => {
                ("CONTRACT_POST", "POST_VIOLATION", "post", "contract:post")
            }
        };
        let origin = self
            .current_seed_name
            .as_ref()
            .map(|name| format!("seed:{}", name))
            .unwrap_or_else(|| "#system:ddn".to_string());
        let condition_span = self.source_span_for_expr(condition);
        if let (Some(spans), Some(outer)) = (&self.contract_condition_spans, &condition_span) {
            if let ExprKind::Eval { thunk, mode: ddonirang_lang::ast::ThunkEvalMode::Bool } = &condition.kind {
                if let ExprKind::Thunk(body) = &thunk.kind {
                    if let [Stmt::Expr { expr, .. }] = body.stmts.as_slice() {
                        if let Some(inner) = self.source_span_for_expr(expr) {
                            let mut spans = spans.borrow_mut();
                            if !spans.iter().any(|(candidate, _)| candidate == outer) {
                                spans.push((outer.clone(), inner));
                            }
                        }
                    }
                }
            }
        }
        let event = DiagEvent {
            madi: self.tick_id,
            seq: 0,
            fault_id: reason.to_string(),
            rule_id: "L0-CONTRACT-01".to_string(),
            reason: reason.to_string(),
            sub_reason: Some(sub_reason.to_string()),
            mode: Some(match mode {
                ddonirang_lang::ContractMode::Alert => "알림".to_string(),
                ddonirang_lang::ContractMode::Abort => "물림".to_string(),
            }),
            contract_kind: Some(contract_kind.to_string()),
            origin: origin.clone(),
            targets: vec![origin],
            sam_hash: None,
            source_span: condition_span,
            expr: Some(ExprTrace {
                tag: tag.to_string(),
                text: None,
            }),
            message: Some(message),
        };
        self.patch_ops.push(PatchOp::EmitSignal {
            signal: Signal::Diag { event },
            targets: Vec::new(),
        });
        if matches!(mode, ddonirang_lang::ContractMode::Abort) {
            self.aborted = true;
        }
    }

    pub(super) fn emit_factor_decomposition_deferred_diag(
        &mut self,
        value: &Value,
        source_span: Option<SourceSpan>,
    ) {
        let (deferred_value, deferred_reason, deferred_route, deferred_bits) = match value {
            Value::Pack(fields) => {
                let raw = fields.get("값").and_then(|raw| match raw {
                    Value::String(text) => Some(text.clone()),
                    _ => None,
                });
                let reason =
                    fields
                        .get(FACTOR_DECOMP_DEFERRED_REASON_KEY)
                        .and_then(|raw| match raw {
                            Value::String(text) => Some(text.clone()),
                            _ => None,
                        });
                let route = fields
                    .get(FACTOR_DECOMP_ROUTE_KEY)
                    .and_then(|raw| match raw {
                        Value::String(text) => Some(text.clone()),
                        _ => None,
                    });
                let bits = fields
                    .get(FACTOR_DECOMP_BITS_KEY)
                    .and_then(|raw| match raw {
                        Value::Fixed64(value) => Some(value.int_part()),
                        _ => None,
                    });
                (raw, reason, route, bits)
            }
            _ => (None, None, None, None),
        };
        let origin = self
            .current_seed_name
            .as_ref()
            .map(|name| format!("seed:{}", name))
            .unwrap_or_else(|| "#system:ddn".to_string());
        let message = match (deferred_value, deferred_reason.clone()) {
            (Some(raw), Some(reason)) => Some(format!("곱수 분해를 지연했습니다({reason}): {raw}")),
            (Some(raw), None) => Some(format!("곱수 분해를 지연했습니다: {raw}")),
            _ => None,
        };
        let agg_suffix = self
            .factor_route_summary_components()
            .map(|(routes, total, _, _, _)| format!(";agg_routes={routes};agg_total={total}"))
            .unwrap_or_default();
        let trace_text = match (deferred_route, deferred_bits) {
            (Some(route), Some(bits)) => Some(format!("route={route};bits={bits}{agg_suffix}")),
            (Some(route), None) => Some(format!("route={route}{agg_suffix}")),
            (None, Some(bits)) => Some(format!("bits={bits}{agg_suffix}")),
            (None, None) => None,
        };
        let event = DiagEvent {
            madi: self.tick_id,
            seq: 0,
            fault_id: NUMERIC_DIAG_REASON_FACTOR_DECOMP_DEFERRED.to_string(),
            rule_id: NUMERIC_DIAG_RULE_ID_FACTOR_DECOMP_DEFERRED.to_string(),
            reason: NUMERIC_DIAG_REASON_FACTOR_DECOMP_DEFERRED.to_string(),
            sub_reason: Some(
                deferred_reason.unwrap_or_else(|| FACTOR_DECOMP_STATUS_DEFERRED.to_string()),
            ),
            mode: Some("알림".to_string()),
            contract_kind: None,
            origin: origin.clone(),
            targets: vec![origin],
            sam_hash: None,
            source_span,
            expr: Some(ExprTrace {
                tag: NUMERIC_DIAG_TAG_FACTOR_DECOMP_DEFERRED.to_string(),
                text: trace_text,
            }),
            message,
        };
        self.patch_ops.push(PatchOp::EmitSignal {
            signal: Signal::Diag { event },
            targets: Vec::new(),
        });
    }

    pub(super) fn notice_math_advice(&mut self, rule: &str, message: &str, source_span: Option<SourceSpan>) {
        let origin = self.current_seed_name.as_ref()
            .map(|name| format!("seed:{name}")).unwrap_or_else(|| "#system:ddn".to_owned());
        let event = DiagEvent {
            madi: self.tick_id, seq: 0,
            fault_id: rule.into(),
            rule_id: rule.into(),
            reason: rule.into(),
            sub_reason: None, mode: Some("알림".into()), contract_kind: None,
            targets: vec![origin.clone()], origin, sam_hash: None, source_span, expr: None,
            message: Some(message.into()),
        };
        self.patch_ops.push(PatchOp::EmitSignal { signal: Signal::Diag { event }, targets: Vec::new() });
    }

    pub(super) fn notice_discarded_result(&mut self, value: &Value) {
        if self.aborted || self.program.program.source_epoch != ddonirang_lang::SourceEpoch::V25 {
            return;
        }
        let Value::SumBranch { owner, branch, payload, .. } = value else { return };
        if !owner.starts_with('(') || !owner.ends_with(")맺음") || branch != "안됨"
            || !payload.contains_key(ddonirang_lang::sum_owner::RESULT_FAILURE_PIN)
        {
            return;
        }
        let origin = self.current_seed_name.as_ref()
            .map(|name| format!("seed:{name}")).unwrap_or_else(|| "#system:ddn".to_owned());
        let event = DiagEvent {
            madi: self.tick_id,
            seq: 0,
            fault_id: "W_DISCARDED_FAILURE".into(),
            rule_id: "W_DISCARDED_FAILURE".into(),
            reason: "DISCARDED_FAILURE".into(),
            sub_reason: None,
            mode: Some("알림".into()),
            contract_kind: None,
            targets: vec![origin.clone()],
            origin,
            sam_hash: None,
            source_span: None,
            expr: None,
            message: Some("안됨을 받지 않고 버렸습니다. 실패할 때 할 일은 안되면으로 적으세요.".into()),
        };
        self.patch_ops.push(PatchOp::EmitSignal {
            signal: Signal::Diag { event },
            targets: Vec::new(),
        });
    }

    pub(super) fn emit_guard_violation(&mut self, expr_id: u64) {
        self.patch_ops.push(PatchOp::GuardViolation {
            entity: EntityId(0),
            rule_id: format!("RULE_GUARD#{}", expr_id),
        });
    }

    pub(super) fn arith_trace(&self, _expr: &Expr, tag: &str) -> ExprTrace {
        ExprTrace {
            tag: tag.to_string(),
            text: None,
        }
    }

    pub(super) fn note_factor_route_from_value(&mut self, value: &Value) {
        let (route, bits) = match value {
            Value::Pack(fields) => {
                let route = fields
                    .get(FACTOR_DECOMP_ROUTE_KEY)
                    .and_then(|raw| match raw {
                        Value::String(route) => Some(route.clone()),
                        _ => None,
                    });
                let bits = fields
                    .get(FACTOR_DECOMP_BITS_KEY)
                    .and_then(|raw| match raw {
                        Value::Fixed64(value) if value.int_part() >= 0 => {
                            Some(value.int_part() as u64)
                        }
                        _ => None,
                    });
                (route, bits)
            }
            _ => (None, None),
        };
        if let Some(route) = route {
            *self.factor_route_counts.entry(route).or_insert(0) += 1;
        }
        if let Some(bits) = bits {
            self.factor_bits_total = self.factor_bits_total.saturating_add(bits as u128);
            self.factor_bits_min = Some(match self.factor_bits_min {
                Some(prev) => prev.min(bits),
                None => bits,
            });
            self.factor_bits_max = self.factor_bits_max.max(bits);
        }
    }

    pub(super) fn flush_factor_route_metrics_resource(&mut self) {
        let Some((summary, total, bit_min, bit_max, bit_sum)) =
            self.factor_route_summary_components()
        else {
            return;
        };
        let policy_summary = factor_policy_summary_text();
        let total_i64 = if total > i64::MAX as u64 {
            i64::MAX
        } else {
            total as i64
        };
        let bit_min_i64 = if bit_min > i64::MAX as u64 {
            i64::MAX
        } else {
            bit_min as i64
        };
        let bit_max_i64 = if bit_max > i64::MAX as u64 {
            i64::MAX
        } else {
            bit_max as i64
        };
        let bit_sum_i64 = if bit_sum > i64::MAX as u128 {
            i64::MAX
        } else {
            bit_sum as i64
        };
        self.resources.insert(
            NUMERIC_FACTOR_ROUTE_SUMMARY_RESOURCE_KEY.to_string(),
            Value::String(summary),
        );
        self.resources.insert(
            NUMERIC_FACTOR_ROUTE_TOTAL_RESOURCE_KEY.to_string(),
            Value::Fixed64(Fixed64::from_i64(total_i64)),
        );
        self.resources.insert(
            NUMERIC_FACTOR_BITS_MIN_RESOURCE_KEY.to_string(),
            Value::Fixed64(Fixed64::from_i64(bit_min_i64)),
        );
        self.resources.insert(
            NUMERIC_FACTOR_BITS_MAX_RESOURCE_KEY.to_string(),
            Value::Fixed64(Fixed64::from_i64(bit_max_i64)),
        );
        self.resources.insert(
            NUMERIC_FACTOR_BITS_SUM_RESOURCE_KEY.to_string(),
            Value::Fixed64(Fixed64::from_i64(bit_sum_i64)),
        );
        self.resources.insert(
            NUMERIC_FACTOR_POLICY_RESOURCE_KEY.to_string(),
            Value::String(policy_summary),
        );
    }

    pub(super) fn emit_factor_route_summary_diag(&mut self) {
        let Some((summary, total, bit_min, bit_max, bit_sum)) =
            self.factor_route_summary_components()
        else {
            return;
        };
        let policy_summary = factor_policy_summary_text();
        let origin = self
            .current_seed_name
            .as_ref()
            .map(|name| format!("seed:{}", name))
            .unwrap_or_else(|| "#system:ddn".to_string());
        let trace_text = format!(
            "routes={summary};total={total};bit_min={bit_min};bit_max={bit_max};bit_sum={bit_sum};policy={policy_summary}"
        );
        let message = format!(
            "곱수 분해경로 집계: {summary} (총 {total}, 비트 최소={bit_min}, 최대={bit_max}, 합={bit_sum}, 정책={policy_summary})"
        );
        let event = DiagEvent {
            madi: self.tick_id,
            seq: 0,
            fault_id: NUMERIC_DIAG_REASON_FACTOR_ROUTE_SUMMARY.to_string(),
            rule_id: NUMERIC_DIAG_RULE_ID_FACTOR_ROUTE_SUMMARY.to_string(),
            reason: NUMERIC_DIAG_REASON_FACTOR_ROUTE_SUMMARY.to_string(),
            sub_reason: None,
            mode: Some("알림".to_string()),
            contract_kind: None,
            origin: origin.clone(),
            targets: vec![origin],
            sam_hash: None,
            source_span: None,
            expr: Some(ExprTrace {
                tag: NUMERIC_DIAG_TAG_FACTOR_ROUTE_SUMMARY.to_string(),
                text: Some(trace_text),
            }),
            message: Some(message),
        };
        self.patch_ops.push(PatchOp::EmitSignal {
            signal: Signal::Diag { event },
            targets: Vec::new(),
        });
    }

    pub(super) fn factor_route_summary_components(&self) -> Option<(String, u64, u64, u64, u128)> {
        if self.factor_route_counts.is_empty() {
            return None;
        }
        let summary = self
            .factor_route_counts
            .iter()
            .map(|(route, count)| format!("{route}={count}"))
            .collect::<Vec<_>>()
            .join(",");
        let total = self
            .factor_route_counts
            .values()
            .fold(0u64, |acc, v| acc.saturating_add(*v));
        let bit_min = self.factor_bits_min.unwrap_or(0);
        let bit_max = self.factor_bits_max;
        let bit_sum = self.factor_bits_total;
        Some((summary, total, bit_min, bit_max, bit_sum))
    }

    pub(super) fn capture_frame_snapshot(&self, locals: &ValueBindings) -> EvalFrameSnapshot {
        self.capture_frame_snapshot_with_locals(locals, true)
    }

    pub(super) fn capture_frame_snapshot_with_locals(
        &self,
        locals: &ValueBindings,
        keep_locals: bool,
    ) -> EvalFrameSnapshot {
        self.capture_frame_for_name(locals, keep_locals, None)
    }

    pub(super) fn capture_frame_for_name(
        &self, locals: &ValueBindings, keep_locals: bool, name: Option<&str>,
    ) -> EvalFrameSnapshot {
        EvalFrameSnapshot {
            changed_name: name.map(|name| (name.to_owned(), locals.lookup(name).cloned(), self.resources.lookup(name).cloned())),
            work_end_requested: self.work_end_requested,
            start_occurrences: self.start_occurrences,
            lifecycle_active:self.compatibility_lifecycle.active,
            source_root_values:self.source_root_values.borrow().clone(),
            result_emissions: self.result_emissions.clone(),
            derived_initialized:self.derived_initialized,
            subject_stage:self.subject_stage.as_ref().map(|stage|stage.borrow().clone()),
            explicit_nfc_provenance: self.explicit_nfc_provenance.clone(),
            locals: (name.is_none() && keep_locals).then(|| locals.clone()),
            resources: if name.is_some() { ValueBindings::default() } else { self.resources.clone() },
            patch_ops: self.patch_ops.clone(),
            guard_rejected: self.guard_rejected,
            // Open calls may retain these snapshots until the deepest call
            // returns. Share untouched scope contents across rollback points.
            const_scopes: self.const_scopes.clone(),
            binding_type_scopes: self.binding_type_scopes.clone(),
            local_body_scopes: self.local_body_scopes.clone(),
            factor_route_counts: self.factor_route_counts.clone(),
            factor_bits_total: self.factor_bits_total,
            factor_bits_min: self.factor_bits_min,
            factor_bits_max: self.factor_bits_max,
            public_observations: self.public_observations.clone(),
            display_outputs: self.display_outputs.clone(),
            root_binding_types: self.root_binding_types.clone(),
            sum_definitions: self.sum_definitions.clone(),
            sum_pattern_bindings: self.sum_pattern_bindings.clone(),
            async_marks: super::AsyncMarks {
                queue_tail: self.pending_async_signals.tail(),
                outbox: self.async_outbox.mark(),
                wait_receipts: self.async_wait_receipts.len(),
            },
        }
    }

    pub(super) fn restore_frame_snapshot(
        &mut self,
        locals: &mut ValueBindings,
        snapshot: &EvalFrameSnapshot,
    ) {
        if let Some((name, local, resource)) = &snapshot.changed_name {
            for (bindings, value) in [(locals, local), (&mut self.resources, resource)] {
                bindings.put_back(name.clone(), value.clone());
            }
        } else {
            if let Some(saved_locals) = &snapshot.locals {
                *locals = saved_locals.clone();
            }
            self.resources = snapshot.resources.clone();
        }
        self.compatibility_lifecycle.active=snapshot.lifecycle_active;
        self.work_end_requested = snapshot.work_end_requested;
        self.start_occurrences = snapshot.start_occurrences;
        *self.source_root_values.borrow_mut()=snapshot.source_root_values.clone();
        self.result_emissions = snapshot.result_emissions.clone();
        self.derived_initialized=snapshot.derived_initialized;
        if let (Some(stage),Some(saved))=(&self.subject_stage,&snapshot.subject_stage) {*stage.borrow_mut()=saved.clone();}
        self.patch_ops = snapshot.patch_ops.clone();
        self.guard_rejected = snapshot.guard_rejected;
        self.const_scopes = snapshot.const_scopes.clone();
        self.binding_type_scopes = snapshot.binding_type_scopes.clone();
        self.local_body_scopes = snapshot.local_body_scopes.clone();
        self.factor_route_counts = snapshot.factor_route_counts.clone();
        self.factor_bits_total = snapshot.factor_bits_total;
        self.factor_bits_min = snapshot.factor_bits_min;
        self.factor_bits_max = snapshot.factor_bits_max;
        self.public_observations = snapshot.public_observations.clone();
        self.explicit_nfc_provenance = snapshot.explicit_nfc_provenance.clone();
        if self.aborted && self.short_promise_abort.is_some() {
            if let Some(group) = self.cancelled_outputs.last_mut() {
                for row in self.display_outputs.iter().skip(snapshot.display_outputs.len()).rev() {
                    group.push_front(row.clone());
                }
            }
        }
        self.display_outputs = snapshot.display_outputs.clone();
        self.root_binding_types = snapshot.root_binding_types.clone();
        self.sum_definitions = snapshot.sum_definitions.clone();
        self.sum_pattern_bindings = snapshot.sum_pattern_bindings.clone();
        // Work that did not happen sent nothing (RD-283).
        self.pending_async_signals.withdraw_after(snapshot.async_marks.queue_tail);
        self.async_outbox.withdraw_after(snapshot.async_marks.outbox);
        self.async_wait_receipts.truncate(snapshot.async_marks.wait_receipts);
    }

    /// The outer boundary reports an unhandled short promise after rollback.
    /// A receiver has already taken the reason and cleared the abort flag.
    pub(super) fn root_abort_error(&self) -> EvalError {
        EvalError::from(match self.short_promise_reason() {
            Some(text) => format!("E_ROOT_PROGRAM_ABORTED: 물림: {text}"),
            None => "E_ROOT_PROGRAM_ABORTED: 실행이 중단되어 결과를 공개하지 않습니다".to_owned(),
        })
    }

    /// Why the short promise that is unwinding was broken, as a person reads it.
    pub(super) fn short_promise_reason(&self) -> Option<String> {
        self.short_promise_abort.as_ref().map(|reason| {
            super::value_bridge::format_value_display_with_nominal(
                reason, self.program.legacy_pack_display, true,
                self.program.source_j1_profile.is_some(), &|leaf| self.nominal_human_text(leaf),
            ).0
        })
    }

    pub(super) fn restore_frame_snapshot_preserving_abort_contract_diag(
        &mut self,
        locals: &mut ValueBindings,
        snapshot: &EvalFrameSnapshot,
    ) {
        let preserved = self.abort_contract_diag_ops_since(snapshot.patch_ops.len());
        self.restore_frame_snapshot(locals, snapshot);
        self.patch_ops.extend(preserved);
    }

    pub(super) fn abort_contract_diag_ops_since(&self, base_len: usize) -> Vec<PatchOp> {
        self.patch_ops
            .iter()
            .skip(base_len)
            .filter_map(|op| match op {
                PatchOp::EmitSignal {
                    signal: Signal::Diag { event },
                    targets,
                } if event.rule_id == "L0-CONTRACT-01" && event.mode.as_deref() == Some("물림") => {
                    Some(PatchOp::EmitSignal {
                        signal: Signal::Diag {
                            event: event.clone(),
                        },
                        targets: targets.clone(),
                    })
                }
                _ => None,
            })
            .collect()
    }

    pub(super) fn source_span_for_expr(&self, expr: &Expr) -> Option<SourceSpan> {
        self.source_span_from_span(&expr.span)
    }

    pub(super) fn source_span_from_span(&self, span: &ddonirang_lang::Span) -> Option<SourceSpan> {
        let origin = &self.program.program.origin;
        if origin.source.is_empty() {
            return None;
        }
        if span.start > origin.source.len() || span.end > origin.source.len() {
            return None;
        }
        let key = (span.start, span.end);
        if let Some(cached) = self.source_span_cache.borrow().get(&key) {
            return Some(cached.clone());
        }
        let (file, site, text) = if self.program.embedded_gaji_canonical_source.is_some() {
            self.program.embedded_original_site(*span)?
        } else {
            (origin.file_path.clone(), *span, origin.source.as_str())
        };
        let (start_line, start_col) = position_to_line_col(text, site.start);
        let (end_line, end_col) = position_to_line_col(text, site.end);
        let result = SourceSpan {
            file,
            start_line,
            start_col: Some(start_col),
            end_line,
            end_col: Some(end_col),
        };
        self.source_span_cache.borrow_mut().insert(key, result.clone());
        Some(result)
    }

    #[allow(dead_code)]
    pub(super) fn resource_exists(&self, name: &str) -> bool {
        if self.resources.contains_key(name) || self.defaults.contains_key(name) {
            return true;
        }
        self.committed_resource_exists(name)
    }

    pub(super) fn committed_resource_exists(&self, name: &str) -> bool {
        self.world.resource_value_ref(name).is_some()
            || self.world.get_resource_fixed64(name).is_some()
            || self.world.get_resource_handle(name).is_some()
    }

    pub(super) fn get_resource(&mut self, name: &str) -> Option<Value> {
        if self.logical_input.is_some() && (name == "입력키" || name.starts_with("샘.키보드.")) {
            self.input_reads.borrow_mut().insert("logical.forbidden_physical".into());
            return None;
        }
        // 원문, 내장 `자원`, 보개 값 접근이 이 실제 읽기 지점을 공유한다.
        // 선언/문자열 검색으로 추정하지 않으므로 단락 평가로 건너뛴 식은 기록되지 않는다.
        if name == "입력키" && self.resources.contains_key(name) {
            self.input_reads.borrow_mut().insert("last_key_name".into());
        }
        if name == "output_log" && self.patch_ops.output_start.is_some() {
            return self.output_log_for_export().map(|(value, _)| value);
        }
        if let Some(value) = self.resources.get(name) {
            return Some(value.clone());
        }
        if let Some(value) = self.world.resource_value_ref(name) {
            let v = if self.tuple_type_plan.equation_result(name) {
                equation_saved_value::decode(value).ok()?
            } else { value_from_resource_value(value) };
            self.resources.insert(name.to_string(), v.clone());
            return Some(v);
        }
        if let Some(value) = self.world.get_resource_fixed64(name) {
            if let Some(spec) = parse_resource_unit_tag(name) {
                let unit_value = UnitValue::from_spec(value, spec);
                let v = Value::Unit(unit_value);
                self.resources.insert(name.to_string(), v.clone());
                return Some(v);
            }
            let v = Value::Fixed64(value);
            self.resources.insert(name.to_string(), v.clone());
            return Some(v);
        }
        if let Some(handle) = self.world.get_resource_handle(name) {
            let v = Value::ResourceHandle(handle);
            self.resources.insert(name.to_string(), v.clone());
            return Some(v);
        }
        if let Some(value) = self.defaults.get(name) {
            let v = value.clone();
            self.resources.insert(name.to_string(), v.clone());
            return Some(v);
        }
        None
    }

    pub(super) fn set_resource(&mut self, name: &str, value: Value) -> Result<(), EvalError> {
        self.set_resource_with_type(name, value, None)
    }

    pub(super) fn set_source_resource(&mut self, name: &str, value: Value, site: NodeId) -> Result<(), EvalError> {
        if value.contains_transient_subject_view(){return Err("E_VC04_READ_SNAPSHOT_ESCAPE: 임자 읽기값은 현재 실행 안에서만 사용할 수 있습니다".to_string().into());}
        let kind = self.tuple_type_plan.for_write(site, name).cloned();
        if self.program.derived_plan.contains(name){return Err(format!("E_DERIVED_DIRECT_WRITE: {name}: 파생 대상에 직접 값을 넣을 수 없습니다").into());}
        let equation=self.tuple_type_plan.equation_write(site,name);
        // The source plan widened the inferred slot, not its initializer.
        // Convert only the stored copy, before checking the exact wire owner.
        let value = if self.program.numeric_constraint_plan.as_ref()
            .is_some_and(|plan| plan.inferred_exact_storage.contains(&site))
            && matches!(&kind, Some(ddonirang_core::platform::RecordFieldType::Named { name }) if name == "정확수")
        {
            super::numeric_values::bind_declared_exact_number(value, &TypeRef::Named("정확수".into()))?
        } else { value };
        self.set_resource_with_source_owner(name, value, kind.as_ref(), equation)?;
        crate::runtime_surface::note_detailed_write(name, || {
            let span = self.program.program.origin.node_spans.get(&site)?;
            self.source_span_from_span(span).map(|place| place.start_line as u64)
        });
        Ok(())
    }

    pub(super) fn set_resource_with_type(&mut self, name: &str, value: Value, kind: Option<&ddonirang_core::platform::RecordFieldType>) -> Result<(), EvalError> {
        if self.program.derived_plan.contains(name){return Err(format!("E_DERIVED_DIRECT_WRITE: {name}: 파생 대상에 직접 값을 넣을 수 없습니다").into());}
        self.set_resource_with_type_owner(name,value,kind)
    }
    pub(super) fn set_resource_with_type_owner(&mut self, name: &str, value: Value, kind: Option<&ddonirang_core::platform::RecordFieldType>) -> Result<(), EvalError> {
        self.set_resource_with_source_owner(name,value,kind,false)
    }
    fn set_resource_with_source_owner(&mut self, name:&str, value:Value, kind:Option<&ddonirang_core::platform::RecordFieldType>, equation:bool)->Result<(),EvalError> {
        if value.contains_transient_subject_view(){return Err("E_VC04_READ_SNAPSHOT_ESCAPE: 임자 읽기값은 지속 상태에 넣을 수 없습니다".to_string().into());}
        if value.contains_source_read_ref() {
            return Err("E_SOURCE_SNAPSHOT_ESCAPE: 호출 한정 원문 참조를 지속 상태에 넣을 수 없습니다".to_string().into());
        }
        // A value may replace its own lane, never shadow another committed
        // lane or an earlier write in this same candidate patch.
        let lane=match &value {
            Value::Fixed64(_) => 0,
            Value::Unit(unit) if parse_resource_unit_tag(name).is_some() || unit.is_dimensionless() => 0,
            Value::ResourceHandle(_) => 1,
            _ => 2,
        };
        let wrong_committed=(lane!=0 && self.world.get_resource_fixed64(name).is_some())
            || (lane!=1 && self.world.get_resource_handle(name).is_some())
            || (lane!=2 && self.world.resource_value_ref(name).is_some());
        let wrong_staged=self.patch_ops.stored_in_other_lane(name,lane);
        if wrong_committed || wrong_staged {
            // The small and large carriers are representations of one
            // source-owned integer. Replace the previous lane explicitly,
            // without admitting a change of the declared number type.
            use ddonirang_core::platform::RecordFieldType;
            let integer_owner = matches!(kind, Some(RecordFieldType::Named { name }) if name == "바른수");
            let previous = self.resources.get(name).cloned().or_else(|| {
                self.world.resource_value_ref(name).map(value_from_resource_value)
                    .or_else(|| self.world.get_resource_fixed64(name).map(Value::Fixed64))
            });
            // A name without one source kind may hold a small number and then a
            // 정확수, which lives in the value lane.
            let exact_owner = kind.is_none() && self.tuple_type_plan.written_without_kind(name);
            let crosses_integer_carriers = match (&value, previous.as_ref()) {
                (Value::Integer(_), Some(Value::Fixed64(v)))
                | (Value::Fixed64(v), Some(Value::Integer(_))) => integer_owner && v.frac_part() == 0,
                (Value::ExactNumber(_) | Value::Rational(_), Some(Value::Fixed64(_)))
                | (Value::Fixed64(_), Some(Value::ExactNumber(_) | Value::Rational(_))) => exact_owner,
                _ => false,
            };
            if !crosses_integer_carriers || parse_resource_unit_tag(name).is_some() {
                // The committed lane may have already been removed by a
                // preceding integer conversion in this candidate patch.
                let staged_integer = (integer_owner || exact_owner) && !wrong_staged
                    && matches!((&value, previous.as_ref()),
                        (Value::Rational(_), Some(Value::ExactNumber(_) | Value::Rational(_))) | (Value::ExactNumber(_), Some(Value::Rational(_))) |
                        (Value::Integer(_), Some(Value::Integer(_)))
                        | (Value::ExactNumber(_), Some(Value::ExactNumber(_)))
                        | (Value::Fixed64(_), Some(Value::Fixed64(_))))
                    && self.patch_ops.removed(name);
                if !staged_integer {
                    return Err("E_RESOURCE_SNAPSHOT_INVALID: 같은 자원 이름이 여러 저장 통로에 있습니다".to_string().into());
                }
            } else {
                self.patch_ops.push(PatchOp::RemoveResource { tag: name.to_owned() });
            }
        }
        if let Some(Value::Tensor(old)) = self.resources.get(name) {
            let Value::Tensor(next) = &value else {
                return Err("Tensor 교체는 같은 원소씨와 모양이어야 합니다".to_string().into());
            };
            if old.element_identity() != next.element_identity() || old.shape() != next.shape() {
                return Err("Tensor 교체 모양 또는 원소씨 불일치".to_string().into());
            }
        }
        match &value {
            Value::Binary64(number) => {
                if let Some(spec) = parse_resource_unit_tag(name) {
                    if number.dim() != spec.dim {
                        return Err(unit_error(UnitError::DimensionMismatch { left: number.dim(), right: spec.dim }));
                    }
                }
                self.patch_ops.push(PatchOp::SetResourceValue {
                    tag: name.to_owned(), value: ResourceValue::Binary64V1(*number),
                });
                self.resources.insert(name.to_owned(), value);
            }
            Value::ExactUnit(unit) => {
                if let Some(spec) = parse_resource_unit_tag(name) {
                    if unit.dim() != spec.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: unit.dim(), right: spec.dim,
                        }));
                    }
                }
                self.patch_ops.push(PatchOp::SetResourceValue {
                    tag: name.to_owned(), value: ResourceValue::ExactUnitV1(unit.clone()),
                });
                self.resources.insert(name.to_owned(), value);
            }
            Value::SourceReadRef(_) => { return Err(super::source_snapshot_calls::reference_escape()); }
            Value::SumBranch {..} => return Err("고름씨나 맺음의 값은 아직 `채비`의 이름에 담을 수 없습니다. 참거짓이나 수, 글로 바꿔 담으세요".to_string().into()),
            Value::FrozenSubjectViewV1(_) => return Err("E_VC04_READ_SNAPSHOT_ESCAPE".to_string().into()),
            // `숫자로` answers with a 나눔수 whose kind the source does not name.
            Value::ExactNumber(_) | Value::Rational(_) if kind.is_none() && self.tuple_type_plan.written_without_kind(name) => {
                let resource = super::value_bridge::resource_value_from_frame_value(&value)?;
                self.patch_ops.push(PatchOp::SetResourceValue { tag: name.to_owned(), value: resource });
                self.resources.insert(name.to_owned(), value);
            }
            Value::Tuple(_) | Value::Rational(_) | Value::Integer(_) | Value::ExactNumber(_) => {
                let kind = kind.ok_or_else(|| EvalError::from(format!("E_TUPLE_PERSISTENCE_UNBOUND: 원문에 결속된 위치별 씨를 확인할 수 없습니다: {name}")))?;
                let resource = resource_value_from_typed_value(&value, kind)?;
                self.patch_ops.push(PatchOp::SetResourceValue { tag: name.to_owned(), value: resource });
                self.resources.insert(name.to_owned(), value);
            }
            Value::Tensor(tensor) => {
                let saved = crate::unit_wire::tensor_to_resource(&tensor).map_err(EvalError::from)?;
                self.patch_ops.push(PatchOp::SetResourceValue { tag: name.to_string(), value: saved });
                self.resources.insert(name.to_string(), value);
            }
            Value::IdentityReference(reference) => {
                self.patch_ops.push(PatchOp::SetResourceValue { tag:name.to_string(),value:ResourceValue::IdentityReference(reference.clone()) });
                self.resources.insert(name.to_string(),value);
            },
            Value::NominalValueV1(nominal) => {
                self.patch_ops.push(PatchOp::SetResourceValue {tag:name.to_owned(),value:ResourceValue::NominalValueV1(nominal.clone())});
                self.resources.insert(name.to_owned(),value);
            }
            Value::SubjectHandleV1(handle) => {
                self.patch_ops.push(PatchOp::SetResourceValue {tag:name.to_owned(),value:ResourceValue::SubjectHandleV1(handle.clone())});
                self.resources.insert(name.to_owned(),value);
            }
            Value::RegisteredAtom(atom) => {
                self.patch_ops.push(PatchOp::SetResourceValue { tag: name.to_string(), value: ResourceValue::RegisteredAtom(atom.clone()) });
                self.resources.insert(name.to_string(), value);
            }
            Value::Bytes(bytes) => {
                self.patch_ops.push(PatchOp::SetResourceValue {
                    tag: name.to_string(), value: ResourceValue::Bytes(bytes.clone()),
                });
                self.resources.insert(name.to_string(), value);
            }
            Value::Fixed64(v) => {
                let v = *v;
                if let Some(spec) = parse_resource_unit_tag(name) {
                    let unit_value = UnitValue::try_from_spec(v, spec).map_err(unit_error)?;
                    self.patch_ops.push(PatchOp::SetResourceFixed64 {
                        tag: name.to_string(),
                        value: v,
                    });
                    self.resources
                        .insert(name.to_string(), Value::Unit(unit_value));
                } else {
                    self.patch_ops.push(PatchOp::SetResourceFixed64 {
                        tag: name.to_string(),
                        value: v,
                    });
                    self.resources.insert(name.to_string(), Value::Fixed64(v));
                }
            }
            Value::Unit(unit) => {
                let unit = *unit;
                if let Some(spec) = parse_resource_unit_tag(name) {
                    if unit.dim != spec.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: unit.dim,
                            right: spec.dim,
                        }));
                    }
                    let stored = unit.to_unit(spec).map_err(unit_error)?;
                    self.patch_ops.push(PatchOp::SetResourceFixed64 {
                        tag: name.to_string(),
                        value: stored,
                    });
                    self.resources.insert(name.to_string(), Value::Unit(unit));
                } else if unit.is_dimensionless() {
                    self.patch_ops.push(PatchOp::SetResourceFixed64 {
                        tag: name.to_string(),
                        value: unit.value,
                    });
                    self.resources
                        .insert(name.to_string(), Value::Fixed64(unit.value));
                } else {
                    // A3-P2: a normal binding keeps its typed UnitValue. The
                    // existing ResourceValue wire already owns its dimension;
                    // a unit suffix in the variable spelling is not required.
                    self.patch_ops.push(PatchOp::SetResourceValue {
                        tag: name.to_string(),
                        value: ResourceValue::Unit(unit),
                    });
                    self.resources.insert(name.to_string(), Value::Unit(unit));
                }
            }
            Value::String(s) => {
                let saved = self.reserved_text(s, "", "text_copy_capacity")?;
                self.patch_ops.push(PatchOp::SetResourceValue {
                    tag: name.to_string(),
                    value: ResourceValue::String(saved),
                });
                self.resources.insert(name.to_string(), value);
            }
            Value::Bool(b) => {
                self.patch_ops.push(PatchOp::SetResourceValue {
                    tag: name.to_string(),
                    value: ResourceValue::Bool(*b),
                });
                self.resources.insert(name.to_string(), value);
            }
            Value::ResourceHandle(handle) => {
                self.patch_ops.push(PatchOp::SetResourceHandle {
                    tag: name.to_string(),
                    handle: *handle,
                });
                self.resources
                    .insert(name.to_string(), value);
            }
            Value::None => return Err("없음은 자원에 대입할 수 없습니다".to_string().into()),
            Value::List(_)
            | Value::Set(_)
            | Value::Map(_)
            | Value::Pack(_)
            | Value::Record { .. }
            | Value::Assertion(_)
            | Value::StateMachine(_)
            | Value::Formula(_) => {
                if parse_resource_unit_tag(name).is_some() {
                    return Err(
                        "단위 태그 자원에는 차림/모음/짝맞춤/묶음/세움값/상태머신값/수식값을 저장할 수 없습니다"
                            .to_string()
                            .into(),
                    );
                }
                let resource_value = if equation {
                    equation_saved_value::encode(&value)?
                } else if runtime_value_contains_tuple(&value) {
                    match kind {
                        Some(kind) => resource_value_from_typed_value(&value, kind)?,
                        // The entries of one 짝맞춤 have no common source kind,
                        // and a 정확수 needs none. Each is saved with its own.
                        None if super::value_bridge::exact_only_in_entries(&value) => super::value_bridge::resource_value_from_frame_value(&value)?,
                        None => return Err("E_TUPLE_PERSISTENCE_UNBOUND: 중첩 위치형의 원문 씨가 필요합니다".to_owned().into()),
                    }
                } else { resource_value_from_value(&value)? };
                self.patch_ops.push(PatchOp::SetResourceValue {
                    tag: name.to_string(),
                    value: resource_value,
                });
                self.resources.insert(name.to_string(), value);
            }
            Value::Template(_) => {
                return Err("글무늬는 자원에 대입할 수 없습니다".to_string().into())
            }
            Value::Regex(_) => return Err("정규식은 자원에 대입할 수 없습니다".to_string().into()),
            Value::Lambda(_) => {
                self.resources
                    .insert(name.to_string(), value);
            }
            Value::TimePolicy(_) | Value::ProgressionRange(_) => { self.resources.insert(name.to_string(),value); }
            Value::View(_) => {
                // Authored 보기값은 실행기 결속만 유지한다. world Patch/hash에 넣지 않는다.
                self.resources.insert(name.to_string(), value);
            }
            Value::SceneElement(_) => { self.resources.insert(name.to_string(), value); }
            Value::Scene(_) | Value::SpaceScene(_) => { self.resources.insert(name.to_string(), value); }
            Value::BogaeRelation(_) => {
                self.resources.insert(name.to_string(), value);
            }
            Value::BogaeComposition(_) => {
                self.resources.insert(name.to_string(), value);
            }
        }
        Ok(())
    }

    /// 이름씨 값의 사람 글: `학생번호(번호=3)`. 이름을 찾지 못하면 `None`이고 지금 글이 그대로 쓰인다.
    fn nominal_human_text(&self, value: &Value) -> Option<String> {
        let Value::NominalValueV1(table) = value else { return None };
        let catalog = self.program.registered_nominal_catalog.as_ref()?;
        let schema = catalog.schema(table.name_type_identity()).filter(|schema| schema.category == 2)?;
        let mut names = self.program.nominal_type_ids().into_iter()
            .filter(|(_, (category, identity))| *category == 2 && identity == table.name_type_identity())
            .map(|(name, _)| name);
        let name = names.next()?;
        if names.next().is_some() { return None; }
        let stage = self.subject_stage.as_ref().map(|stage| stage.borrow());
        let references = stage.as_ref().map(|stage| stage.reference_context()).transpose().ok()?;
        let values = crate::unit_wire::read_registered_nominal_slots(
            table, catalog, references.as_ref(), &self.program.registered_atom_contracts).ok()?;
        // 칸은 원문에 적은 차례로 보인다.
        let order = self.program.products.get(&name)?;
        let mut parts = Vec::with_capacity(schema.slots.len());
        for param in &order.params {
            let slot = schema.slots.iter().find(|slot| slot.label == param.pin_name)?;
            let field = value_from_resource_value(values.get(&slot.identity)?);
            let (structured, human) = super::value_bridge::format_value_display_with_nominal(
                &field, self.program.legacy_pack_display, true, self.program.source_j1_profile.is_some(), &|leaf| self.nominal_human_text(leaf));
            parts.push(format!("{}={}", slot.label, human.unwrap_or(structured)));
        }
        if parts.len() != schema.slots.len() { return None; }
        // 얽은 작품에서는 이름 앞에 모듬 주소가 붙는다. 사람이 적은 이름만 보인다.
        Some(format!("{}({})", crate::condition_hooks::without_addresses(&name), parts.join(", ")))
    }

    pub(super) fn append_output_log(&mut self, value: Value) -> Result<(), EvalError> {
        if value.contains_source_read_ref() { return Err(super::source_snapshot_calls::reference_escape()); }
        // A template can still be passed as data. At display time a bare
        // template must satisfy the same placeholders as an empty argument pack.
        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
            if let Value::Template(template) = &value {
                super::value_bridge::render_template(template, &BTreeMap::new())?;
            }
        }
        let compatibility_none = matches!(value, Value::None)
            && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25;
        let (display_text, human_composite) = if compatibility_none {
            ("없음".into(), None)
        } else {
            super::value_bridge::format_value_display_with_nominal(&value, self.program.legacy_pack_display,
                self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25,
                self.program.source_j1_profile.is_some(), &|leaf| self.nominal_human_text(leaf))
        };
        #[cfg(test)]
        let human_composite = if self.program.english_trial && matches!(&value, Value::Bool(_) | Value::List(_)) {
            Some(super::value_bridge::english_trial_display(&value))
        } else {
            human_composite
        };
        // Teul display was emitted separately from its stored state. Keep
        // that behavior in recorded replay without inspecting or removing keys.
        if self.program.legacy_replay_display_only {
            let line_no = self.display_outputs.len().saturating_add(1).min(i64::MAX as usize) as i64;
            self.display_outputs.push(crate::output_display::CapturedOutput::from_value(
                self.tick_id, line_no, display_text, &value, human_composite,
            ));
            return Ok(());
        }
        // Only the engine's own plain log can borrow its committed prefix.
        // A user resource, a restored full log or a nonstandard row keeps
        // the existing path, including all of its admission checks.
        let start = if self.patch_ops.output_start.is_none()
            && !self.patch_ops.stored("output_log")
            && !self.patch_ops.removed("output_log")
            && !self.resources.contains_key("output_log")
            && !self.program.top_level_decl_names.contains("output_log")
            && !self.program.program.origin.source.contains("output_log")
            && !self.tuple_type_plan.equation_result("output_log")
        {
            self.world.resource_value_iter().find_map(|(name, value)| {
                let ResourceValue::List(rows) = value else { return None; };
                (name == "output_log" && !rows.is_empty()
                    && rows.iter().all(|row| crate::output_display::plain_log_row(row).is_some()))
                    .then_some((self.patch_ops.len(), rows.len()))
            })
        } else { None };
        let mut entries = if start.is_some() { Vec::new() } else {
            self.take_list_resource("output_log")
        };
        let prefix = start.or(self.patch_ops.output_start).map_or(0, |(_, len)| len);
        let line_no = prefix.saturating_add(entries.len()).saturating_add(1).min(i64::MAX as usize) as i64;
        let mut row = BTreeMap::new();
        let insert = |row: &mut BTreeMap<String, MapEntry>, key: &str, value: Value| {
            let key_value = Value::String(key.to_string());
            row.insert(
                map_key_canon(&key_value),
                MapEntry {
                    key: key_value,
                    value,
                },
            );
        };
        insert(
            &mut row,
            "tick",
            Value::Fixed64(Fixed64::from_i64(self.tick_id.min(i64::MAX as u64) as i64)),
        );
        insert(
            &mut row,
            "line_no",
            Value::Fixed64(Fixed64::from_i64(line_no)),
        );
        insert(&mut row, "kind", Value::String("output".to_string()));
        // The existing compatibility CLI displays None as `없음`. Keep the
        // typed value and V25 presentation unchanged; do not coerce state.
        insert(&mut row, "text", Value::String(if compatibility_none{"없음".into()}else{value_to_string(&value)}));
        self.display_outputs.push(crate::output_display::CapturedOutput::from_value(
            self.tick_id, line_no, display_text, &value, human_composite,
        ));
        entries.push(Value::Map(row));
        // The first line of a madi is staged in full, with every check. Later
        // lines only mark their place: copying the whole log for each one made
        // a madi cost the square of its lines. `settle_output_log` fills the
        // last mark, the only one that reaches the world.
        if self.patch_ops.last_value_at("output_log").is_some() {
            self.patch_ops.push(PatchOp::SetResourceValue {
                tag: "output_log".into(), value: ResourceValue::List(Vec::new()),
            });
            self.resources.insert("output_log".into(), Value::List(entries));
            return Ok(());
        }
        self.set_resource("output_log", Value::List(entries))?;
        if let Some(start) = start { self.patch_ops.output_start = Some(start); }
        Ok(())
    }

    // Rebuild the old full shape only at a boundary. The first write used
    // to contain the previous rows and the first new one, not the entire madi.
    pub(super) fn output_log_for_export(&self) -> Option<(Value, PatchLog)> {
        let (at, count) = self.patch_ops.output_start?;
        let (_, ResourceValue::List(prefix)) = self.world.resource_value_iter()
            .find(|(name, _)| *name == "output_log")? else { return None; };
        let Value::List(suffix) = self.resources.get("output_log")? else { return None; };
        if prefix.len() != count || suffix.is_empty() { return None; }
        // append_output_log already checked every row of this immutable
        // prefix. Restore the plain fields directly, without running the
        // general map decoder for every previous line at each boundary.
        let mut rows = Vec::with_capacity(prefix.len() + suffix.len());
        for row in prefix {
            let ResourceValue::Map(fields) = row else { return None; };
            let mut restored = BTreeMap::new();
            for (key, field) in fields {
                let ResourceValue::String(name) = &field.key else { return None; };
                let value = match &field.value {
                    ResourceValue::Fixed64(number) => Value::Fixed64(*number),
                    ResourceValue::String(text) => Value::String(text.clone()),
                    _ => return None,
                };
                restored.insert(key.clone(), MapEntry { key: Value::String(name.clone()), value });
            }
            rows.push(Value::Map(restored));
        }
        rows.extend_from_slice(suffix);
        let log = Value::List(rows);
        let mut patch = self.patch_ops.clone();
        let mut first = prefix.clone();
        first.push(resource_value_from_value(&suffix[0]).ok()?);
        patch.replace_value_at(at, "output_log", ResourceValue::List(first));
        patch.output_start = None;
        Some((log, patch))
    }

    pub(super) fn expand_output_log(&mut self) -> Result<(), EvalError> {
        if self.patch_ops.output_start.is_some() {
            let (log, patch) = self.output_log_for_export()
                .ok_or_else(|| EvalError::from("보여주기 기록을 이어 붙일 수 없습니다".to_string()))?;
            self.resources.insert("output_log".into(), log);
            self.patch_ops = patch;
        }
        Ok(())
    }

    /// Give the last staged output log its real rows before the patch leaves.
    pub(super) fn settle_output_log(&mut self) -> Result<(), EvalError> {
        // The first staged write must still hold the original prefix and its
        // first new line. For a later write, reuse the admitted resource
        // prefix instead of encoding every old row from the exported Value.
        let final_rows = if let Some((first, count)) = self.patch_ops.output_start {
            let last = self.patch_ops.last_value_at("output_log");
            if last.is_some_and(|last| last != first) {
                let prefix = self.world.resource_value_ref("output_log");
                let suffix = self.resources.get("output_log");
                match (prefix, suffix) {
                    (Some(ResourceValue::List(prefix)), Some(value @ Value::List(suffix)))
                        if prefix.len() == count && !suffix.is_empty() =>
                    {
                        let ResourceValue::List(tail) = &resource_value_from_value(value)? else {
                            return Err(EvalError::from("보여주기 기록을 이어 붙일 수 없습니다".to_string()));
                        };
                        let mut rows = Vec::with_capacity(prefix.len() + tail.len());
                        rows.extend_from_slice(prefix);
                        rows.extend_from_slice(tail);
                        Some(ResourceValue::List(rows))
                    }
                    _ => None,
                }
            } else { None }
        } else { None };
        // The returned run resources and explicit reads still need the Value.
        self.expand_output_log()?;
        let Some(staged) = self.patch_ops.last_value("output_log") else { return Ok(()); };
        // Only a mark is empty. A log staged in full already holds every row.
        if matches!(staged, ResourceValue::List(rows) if !rows.is_empty()) {
            return Ok(());
        }
        if let Some(rows) = final_rows {
            self.patch_ops.replace_last_value("output_log", rows);
        } else if let Some(log @ Value::List(_)) = self.resources.get("output_log") {
            let rows = resource_value_from_value(log)?;
            self.patch_ops.replace_last_value("output_log", rows);
        }
        Ok(())
    }

    pub(super) fn take_list_resource(&mut self, name: &str) -> Vec<Value> {
        if let Some(mut value) = self.resources.remove(name) {
            if let Value::List(items) = &mut value { return std::mem::take(items); }
        }
        // The first line of a madi takes the log from the world. Going through
        // `get_resource` would copy it twice more only to drop both copies.
        if name == "output_log" && !self.tuple_type_plan.equation_result(name) {
            if let Some((_, log @ ResourceValue::List(_))) = self.world.resource_value_iter().find(|(tag, _)| *tag == name) {
                if let Value::List(items) = &mut value_from_resource_value(log) { return std::mem::take(items); }
            }
        }
        match &mut self.get_resource(name) {
            Some(Value::List(items)) => {
                self.resources.remove(name);
                std::mem::take(items)
            }
            _ => {
                self.resources.remove(name);
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod ordinary_remainder_panic_regression {
    use super::*;

    fn evaluate(source: &str) -> Result<DdnRunOutput, EvalError> {
        let program = DdnProgram::from_v25_source(source, "remainder-probe.ddn").unwrap();
        let input = InputSnapshot {
            tick_id: 0, dt: Fixed64::from_i64(1), keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: Vec::new(), net_events: Vec::new(),
            frame_source: ddonirang_core::InputSource::Person, rng_seed: 0,
        };
        DdnRunner::new(program, crate::runtime_surface::DEFAULT_UPDATE_NAME)
            .run_named_seed(&NuriWorld::new(), &input, &HashMap::new(), None,
                crate::runtime_surface::DEFAULT_UPDATE_NAME, false)
    }

    #[test]
    fn minimum_raw_remainder_raw_source_returns_existing_overflow() {
        let program = DdnProgram::from_v25_source("1 보여주기.", "remainder-probe.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let context = EvalContext::new(&program, &world, &defaults, None,
            ddonirang_lang::InputState::new(0,0), 0, 0, None);
        let error = context.eval_infix("%", Value::Fixed64(Fixed64::from_raw_i64(i64::MIN)),
            Value::Fixed64(Fixed64::from_raw_i64(-1)))
            .err().expect("overflow must reject the update");
        assert!(matches!(error, EvalError::ArithmeticFault(
            ddonirang_core::ArithmeticFaultKind::Overflow)));
    }

    #[test]
    fn ordinary_raw_source_remainders_and_zero_error_are_preserved() {
        for (source, expected) in [
            ("(5.0 % 2.0) 보여주기.\n", "1/1"),
            ("(-5.0 % 2.0) 보여주기.\n", "-1/1"),
            ("(5.0 % -2.0) 보여주기.\n", "1/1"),
        ] {
            let output = evaluate(source).unwrap();
            assert_eq!(output.display_outputs.iter().map(|row| row.text.as_str())
                .collect::<Vec<_>>(), vec![expected]);
        }
        let error = evaluate("(5.0 % 0.0) 보여주기.\n")
            .err().expect("zero divisor must reject the update");
        assert!(error.message().contains("0으로 나눌 수 없습니다"));
    }
}

#[cfg(test)]
mod nominal_distinction_tests {
    use super::*;

    /// 맨 바깥 `보여주기`의 식을 셈해 이름씨 값의 사람 글을 돌려준다.
    fn shown(source: &str) -> Vec<Result<Option<String>, EvalError>> {
        let mut program = DdnProgram::from_v25_source(source, "이름씨.ddn").unwrap();
        program.prepare_temporary_source_execution().unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let mut locals = ValueBindings::default();
        program.program.root_stmts.iter().filter_map(|statement| match statement {
            Stmt::Show { expr, .. } => Some(expr),
            _ => None,
        }).map(|expr| context.eval_expr(&mut locals, expr).map(|value| context.nominal_human_text(&value))).collect()
    }

    #[test]
    fn a_name_kind_value_is_shown_with_its_name_and_fields_in_declared_order() {
        let texts = shown("학생번호:이름씨 := { 번호:바른수. }. 사람:이름씨 := { 이름:글. 나이:바른수. }. 학생:이름씨 := { 번:학생번호. 반:바른수. }. \
            ((번호=3)인 학생번호) 보여주기. ((나이=12, 이름=\"철수\")인 사람) 보여주기. ((번=(번호=7)인 학생번호, 반=2)인 학생) 보여주기. (1 + 2) 보여주기.");
        let texts: Vec<_> = texts.into_iter().map(|text| text.ok().flatten()).collect();
        assert_eq!(texts, vec![
            Some("학생번호(번호=3)".to_string()), Some("사람(이름=철수, 나이=12)".to_string()),
            Some("학생(번=학생번호(번호=7), 반=2)".to_string()), None,
        ]);
    }

    #[test]
    fn a_list_does_not_mix_two_name_kinds_and_names_both() {
        let results = shown("학생번호:이름씨 := { 번호:바른수. }. 물건번호:이름씨 := { 번호:바른수. }. \
            차림[(번호=3)인 학생번호, (번호=4)인 학생번호] 보여주기. 차림[(번호=3)인 학생번호, (번호=3)인 물건번호] 보여주기. 차림[(번호=3)인 학생번호, 3] 보여주기.");
        assert!(results[0].is_ok());
        for (result, wrong) in results[1..].iter().zip(["물건번호", "바른수"]) {
            match result {
                Err(EvalError::TypeMismatch { pin, expected, actual, .. }) =>
                    assert_eq!((pin.as_str(), expected.as_str(), actual.as_str()), ("차림 원소", "학생번호", wrong)),
                other => panic!("섞인 차림이 거부되지 않았다: {:?}", other.as_ref().map(|_| ()).map_err(|_| ())),
            }
        }
    }
}
