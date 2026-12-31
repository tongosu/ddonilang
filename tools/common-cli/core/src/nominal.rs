//! R5 genuine canonical value carriers. These are data, not catalog admission
//! or identity issuers. The shared runtime must bind every ID/type to its
//! recorded catalog before construction or restoration becomes usable.
use crate::platform::{RecordFieldType, ResourceValue};
use crate::saved_rational::ExactDisplayIntent;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::{fmt, sync::Arc};

/// In-memory authority to use deterministic temporary subject identities in
/// one invocation. Canonical encoders never write this marker.
#[derive(Clone)]
pub struct TemporarySubjectScope(Arc<()>);

impl TemporarySubjectScope {
    pub fn new() -> Self {
        Self(Arc::new(()))
    }
}

impl fmt::Debug for TemporarySubjectScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TemporarySubjectScope")
    }
}

impl PartialEq for TemporarySubjectScope {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for TemporarySubjectScope {}

#[derive(Clone, Debug)]
pub struct NominalSlotTableV1 {
    name_type_identity: [u8; 32],
    body: Arc<Vec<u8>>,
    node_count: usize,
    temporary_scope: Option<TemporarySubjectScope>,
    has_unscoped_subject: bool,
    // Separate presentation metadata. Canonical body, equality and custody
    // are deliberately independent of how an equal exact number was written.
    display_leaves: Vec<ExactDisplayLeaf>,
}

impl PartialEq for NominalSlotTableV1 {
    fn eq(&self, other: &Self) -> bool {
        self.name_type_identity == other.name_type_identity && self.body == other.body
            && self.node_count == other.node_count && self.temporary_scope == other.temporary_scope
            && self.has_unscoped_subject == other.has_unscoped_subject
    }
}
impl Eq for NominalSlotTableV1 {}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExactDisplayPath {
    List(usize),
    Tuple(usize),
    Field(String),
    SetMember(String),
    MapKey(String),
    MapValue(String),
    NominalSlot(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExactDisplayLeaf {
    pub path: Vec<ExactDisplayPath>,
    pub value_sha256: String,
    pub intent: ExactDisplayIntent,
    pub integer: bool,
}

fn canonical_key(value: &ResourceValue) -> String {
    let mut bytes = Vec::new();
    value.encode_canon(&mut bytes);
    hex_bytes(&bytes)
}
fn hex_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes { write!(&mut text, "{byte:02x}").expect("String formatter"); }
    text
}
fn exact_leaf(value: &ResourceValue, path: Vec<ExactDisplayPath>) -> Option<ExactDisplayLeaf> {
    let (intent, integer) = match value {
        ResourceValue::RationalV1(number) => (number.display_intent(), false),
        ResourceValue::ExactUnitV1(number) => (number.saved_magnitude().display_intent(), false),
        ResourceValue::IntegerV1(_) => (ExactDisplayIntent::Neutral, true),
        ResourceValue::ExactNumberV1(number) if number.number().to_rational().is_ok() =>
            (ExactDisplayIntent::Decimal, false),
        _ => return None,
    };
    let mut bytes = Vec::new();
    value.encode_canon(&mut bytes);
    Some(ExactDisplayLeaf { path, value_sha256: format!("{:x}", Sha256::digest(&bytes)), intent, integer })
}

fn child_path(path: &[ExactDisplayPath], child: ExactDisplayPath) -> Vec<ExactDisplayPath> {
    let mut result = path.to_vec();
    result.push(child);
    result
}

/// Record actual exact leaves in stable logical paths. Registered nominal
/// tables supply the metadata of their already validated, canonical slots.
pub fn collect_exact_display_leaves(value: &ResourceValue) -> Vec<ExactDisplayLeaf> {
    collect_display_leaves(value, |_| false)
}

/// An exact number has no display flag in its canonical bytes. A decimal
/// entry may therefore identify a rational exact number only on reopening.
/// Unmarked numbers keep the old record coverage, including mixed lists.
#[doc(hidden)]
pub fn collect_display_leaves(
    value: &ResourceValue, marked: impl Fn(&[ExactDisplayPath]) -> bool,
) -> Vec<ExactDisplayLeaf> {
    use ExactDisplayPath as Part;
    let mut leaves = Vec::new();
    let mut pending = vec![(Vec::new(), value)];
    while let Some((path, value)) = pending.pop() {
        match value {
            ResourceValue::ExactNumberV1(number) if number.decimal_display() || marked(&path) => {
                if let Some(leaf) = exact_leaf(value, path) { leaves.push(leaf); }
            }
            ResourceValue::RationalV1(_) | ResourceValue::ExactUnitV1(_) | ResourceValue::IntegerV1(_) =>
                leaves.push(exact_leaf(value, path).expect("exact display value")),
            ResourceValue::NominalValueV1(table) | ResourceValue::SubjectPayloadV1(table) => {
                for leaf in &table.display_leaves {
                    let mut leaf = leaf.clone();
                    leaf.path.splice(..0, path.iter().cloned());
                    leaves.push(leaf);
                }
            }
            ResourceValue::List(items) => for (index, item) in items.iter().enumerate() {
                pending.push((child_path(&path, Part::List(index)), item));
            },
            ResourceValue::Tuple { items, .. } => for (index, item) in items.iter().enumerate() {
                pending.push((child_path(&path, Part::Tuple(index)), item));
            },
            ResourceValue::Record { fields, .. } => for (name, item) in fields {
                pending.push((child_path(&path, Part::Field(name.clone())), item));
            },
            ResourceValue::Set(items) => for item in items.values() {
                pending.push((child_path(&path, Part::SetMember(canonical_key(item))), item));
            },
            ResourceValue::Map(items) => for entry in items.values() {
                let key = canonical_key(&entry.key);
                pending.push((child_path(&path, Part::MapKey(key.clone())), &entry.key));
                pending.push((child_path(&path, Part::MapValue(key)), &entry.value));
            },
            _ => {}
        }
    }
    leaves.sort_by(|a,b| a.path.cmp(&b.path));
    leaves
}

/// Validate full path/value/type coverage before changing any presentation.
/// The caller retains responsibility for the external record's seal.
pub fn restore_exact_display_leaves(value: &mut ResourceValue, leaves: &[ExactDisplayLeaf]) -> Result<(), &'static str> {
    use ExactDisplayPath as Part;
    let hints: BTreeMap<_,_> = leaves.iter().map(|leaf| (leaf.path.as_slice(), leaf.intent)).collect();
    let actual = collect_display_leaves(value, |path| hints.contains_key(path));
    if actual.len() != leaves.len() || actual.iter().zip(leaves).any(|(a,b)|
        a.path != b.path || a.value_sha256 != b.value_sha256 || a.integer != b.integer
            || (b.integer && b.intent != ExactDisplayIntent::Neutral)) {
        return Err("exact display leaf mismatch");
    }
    if leaves.is_empty() { return Ok(()); }
    let mut pending = vec![(Vec::new(), value)];
    while let Some((path, value)) = pending.pop() {
        match value {
            ResourceValue::ExactNumberV1(number) => {
                if let Some(hint) = hints.get(path.as_slice()) {
                    if *hint != ExactDisplayIntent::Decimal || number.number().to_rational().is_err() {
                        return Err("exact number decimal intent mismatch");
                    }
                    if !number.decimal_display() { Arc::make_mut(number).mark_decimal_display(); }
                }
            }
            ResourceValue::RationalV1(number) => {
                let hint = hints[path.as_slice()];
                if number.display_intent() != hint { *number = number.with_display_intent(hint); }
            }
            ResourceValue::ExactUnitV1(number) => {
                let hint = hints[path.as_slice()];
                if number.saved_magnitude().display_intent() != hint { *number = number.with_display_intent(hint); }
            }
            ResourceValue::NominalValueV1(table) | ResourceValue::SubjectPayloadV1(table) => {
                let desired = table.display_leaves.iter().map(|leaf| {
                    let mut key = path.clone();
                    key.extend_from_slice(&leaf.path);
                    hints[key.as_slice()]
                }).collect::<Vec<_>>();
                if table.display_leaves.iter().zip(&desired).any(|(leaf,hint)| leaf.intent != *hint) {
                    for (leaf,hint) in Arc::make_mut(table).display_leaves.iter_mut().zip(desired) {
                        leaf.intent = hint;
                    }
                }
            }
            ResourceValue::List(items) => for (index, item) in items.iter_mut().enumerate() {
                pending.push((child_path(&path, Part::List(index)), item));
            },
            ResourceValue::Tuple { items, .. } => for (index, item) in items.iter_mut().enumerate() {
                pending.push((child_path(&path, Part::Tuple(index)), item));
            },
            ResourceValue::Record { fields, .. } => for (name, item) in fields {
                pending.push((child_path(&path, Part::Field(name.clone())), item));
            },
            ResourceValue::Set(items) => for item in items.values_mut() {
                pending.push((child_path(&path, Part::SetMember(canonical_key(item))), item));
            },
            ResourceValue::Map(items) => for entry in items.values_mut() {
                let key = canonical_key(&entry.key);
                pending.push((child_path(&path, Part::MapKey(key.clone())), &mut entry.key));
                pending.push((child_path(&path, Part::MapValue(key)), &mut entry.value));
            },
            _ => {}
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NominalCarrierError { LimitExceeded, DuplicateOrUnsortedSlot, SubjectPayloadInValue, ForeignTemporaryScope }

impl NominalSlotTableV1 {
    /// Takes resolved slots in exact SlotID order, not declaration spelling.
    /// No arbitrary-byte constructor exists: children use the common writer.
    pub fn from_slots(
        name_type_identity: [u8; 32],
        slots: &[([u8; 32], RecordFieldType, ResourceValue)],
        byte_limit: usize,
        node_budget: usize,
    ) -> Result<Self, NominalCarrierError> {
        use NominalCarrierError as Error;
        if byte_limit < 42 || node_budget == 0 {
            return Err(Error::LimitExceeded);
        }
        if slots.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(Error::DuplicateOrUnsortedSlot);
        }
        let mut remaining_nodes = node_budget - 1;
        // Preflight all children before allocating the output; a bounded probe
        // uses the same canonical writer and a shared materialization budget.
        let mut length = 42usize; // version + NameTypeID + slot count
        let mut temporary_scope: Option<TemporarySubjectScope> = None;
        let mut has_unscoped_subject = false;
        for (_, kind, child) in slots {
            let (type_length, type_nodes) = kind.canonical_measure(byte_limit, remaining_nodes).ok_or(Error::LimitExceeded)?;
            remaining_nodes = remaining_nodes.checked_sub(type_nodes).ok_or(Error::LimitExceeded)?;
            let (child_length, child_nodes) = child.canonical_measure(byte_limit, remaining_nodes).ok_or(Error::LimitExceeded)?;
            remaining_nodes = remaining_nodes.checked_sub(child_nodes).ok_or(Error::LimitExceeded)?;
            let mut pending = vec![child];
            while let Some(value) = pending.pop() {
                let scope = match value {
                    ResourceValue::SubjectPayloadV1(_) => return Err(Error::SubjectPayloadInValue),
                    ResourceValue::SubjectHandleV1(handle) => {
                        has_unscoped_subject |= handle.temporary_scope.is_none();
                        handle.temporary_scope.as_ref()
                    }
                    ResourceValue::IdentityReference(reference) => {
                        has_unscoped_subject |= reference.temporary_scope.is_none();
                        reference.temporary_scope.as_ref()
                    }
                    ResourceValue::NominalValueV1(table) => {
                        has_unscoped_subject |= table.has_unscoped_subject;
                        table.temporary_scope.as_ref()
                    }
                    ResourceValue::List(items) | ResourceValue::Tuple { items, .. } => { pending.extend(items); None }
                    ResourceValue::Set(items) => { pending.extend(items.values()); None }
                    ResourceValue::Map(items) => {
                        for entry in items.values() { pending.push(&entry.key); pending.push(&entry.value); }
                        None
                    }
                    ResourceValue::Record { fields, .. } => { pending.extend(fields.values()); None }
                    _ => None,
                };
                if let Some(scope) = scope {
                    if temporary_scope.as_ref().is_some_and(|current| current != scope) {
                        return Err(Error::ForeignTemporaryScope);
                    }
                    temporary_scope.get_or_insert_with(|| scope.clone());
                }
            }
            length = length.checked_add(48).and_then(|n| n.checked_add(type_length))
                .and_then(|n| n.checked_add(child_length)).filter(|n| *n <= byte_limit).ok_or(Error::LimitExceeded)?;
        }
        let mut body = Vec::with_capacity(length);
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&name_type_identity);
        body.extend_from_slice(&(slots.len() as u64).to_le_bytes());
        for (slot, kind, child) in slots {
            body.extend_from_slice(slot);
            let type_length = kind.canonical_measure(byte_limit, node_budget).ok_or(Error::LimitExceeded)?.0;
            body.extend_from_slice(&(type_length as u64).to_le_bytes());
            kind.encode_canon(&mut body);
            let child_length = child.canonical_byte_length(byte_limit, node_budget).ok_or(Error::LimitExceeded)?;
            body.extend_from_slice(&(child_length as u64).to_le_bytes());
            child.encode_canon(&mut body);
        }
        debug_assert_eq!(body.len(), length);
        let mut display_leaves = Vec::new();
        for (slot, _, value) in slots {
            let part = ExactDisplayPath::NominalSlot(hex_bytes(slot));
            for mut leaf in collect_exact_display_leaves(value) {
                leaf.path.insert(0, part.clone());
                display_leaves.push(leaf);
            }
        }
        display_leaves.sort_by(|a,b| a.path.cmp(&b.path));
        Ok(Self { name_type_identity, body:Arc::new(body), node_count:node_budget-remaining_nodes,
            temporary_scope, has_unscoped_subject, display_leaves })
    }

    pub fn name_type_identity(&self) -> &[u8; 32] { &self.name_type_identity }
    pub fn canonical_body(&self) -> &[u8] { &self.body }
    pub fn node_count(&self) -> usize { self.node_count }
    /// Apply the separate metadata to the typed, catalog-checked slot value
    /// reconstructed from the canonical body.
    pub fn restore_slot_display(&self, slot: &[u8;32], value: &mut ResourceValue) -> Result<(), &'static str> {
        let part=ExactDisplayPath::NominalSlot(hex_bytes(slot));
        let desired=self.display_leaves.iter().filter(|leaf| leaf.path.first()==Some(&part))
            .cloned().map(|mut leaf| { leaf.path.remove(0); leaf }).collect::<Vec<_>>();
        restore_exact_display_leaves(value,&desired)
    }

    pub fn belongs_to_subject_scope(&self, owner: Option<&TemporarySubjectScope>) -> bool {
        match owner {
            Some(owner) => !self.has_unscoped_subject && self.temporary_scope.as_ref().is_none_or(|scope| scope == owner),
            None => self.temporary_scope.is_none(),
        }
    }
}

/// A Subject value is an identity-bearing handle, never a payload or an
/// explicit 가리킴. Generation is fixed to zero by this R5 profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubjectHandleV1 {
    pub name_type_identity: [u8; 32],
    pub world_identity: [u8; 32],
    pub subject_identity: [u8; 32],
    pub temporary_scope: Option<TemporarySubjectScope>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    fn boolean_slot(id:u8)->([u8;32],RecordFieldType,ResourceValue) {
        ([id;32],RecordFieldType::Named{name:"참거짓".into()},ResourceValue::Bool(true))
    }
    #[test]
    fn r5_exact_nominal_payload_and_handle_are_distinct() {
        let slots=[boolean_slot(2)];
        let table=Arc::new(NominalSlotTableV1::from_slots([1;32],&slots,4096,20).unwrap());
        let nominal=ResourceValue::NominalValueV1(table.clone());
        let payload=ResourceValue::SubjectPayloadV1(table.clone());
        let mut expected=vec![0x11,1,0];expected.extend_from_slice(&[1;32]);
        expected.extend_from_slice(&1u64.to_le_bytes());expected.extend_from_slice(&[2;32]);
        let mut ty=Vec::new();slots[0].1.encode_canon(&mut ty);
        expected.extend_from_slice(&(ty.len() as u64).to_le_bytes());expected.extend_from_slice(&ty);
        expected.extend_from_slice(&2u64.to_le_bytes());expected.extend_from_slice(&[1,1]);
        let mut actual=Vec::new();nominal.encode_canon(&mut actual);assert_eq!(actual,expected);
        assert_eq!(nominal.canonical_byte_length(actual.len(),3),Some(actual.len()));
        assert_eq!(nominal.canonical_byte_length(actual.len(),2),None);
        let mut payload_bytes=Vec::new();payload.encode_canon(&mut payload_bytes);
        assert_eq!(payload_bytes[0],0x13);assert_eq!(&payload_bytes[1..],&actual[1..]);
        assert_ne!(nominal,payload);assert_ne!(nominal.canon_key(),payload.canon_key());
        let other=ResourceValue::NominalValueV1(Arc::new(NominalSlotTableV1::from_slots([3;32],&slots,4096,20).unwrap()));
        assert_ne!(nominal,other);assert_ne!(nominal.canon_key(),other.canon_key());
        let handle=ResourceValue::SubjectHandleV1(Box::new(SubjectHandleV1{name_type_identity:[1;32],world_identity:[2;32],subject_identity:[3;32], temporary_scope: None,}));
        let mut bytes=Vec::new();handle.encode_canon(&mut bytes);
        assert_eq!(bytes.len(),107);assert_eq!(&bytes[..3],&[0x12,1,0]);
        assert_eq!(&bytes[3..35],&[1;32]);assert_eq!(&bytes[35..67],&[2;32]);
        assert_eq!(&bytes[67..99],&[3;32]);assert_eq!(&bytes[99..],&0u64.to_le_bytes());
    }
    #[test]
    fn r5_slots_reject_duplicate_unsorted_payload_and_excess_budget() {
        use NominalCarrierError as E;
        for slots in [vec![boolean_slot(2),boolean_slot(2)],vec![boolean_slot(3),boolean_slot(2)]] {
            assert_eq!(NominalSlotTableV1::from_slots([1;32],&slots,4096,20),Err(E::DuplicateOrUnsortedSlot));
        }
        let slots=[boolean_slot(2),boolean_slot(3)];
        assert_eq!(NominalSlotTableV1::from_slots([1;32],&slots,4096,4),Err(E::LimitExceeded));
        let table=NominalSlotTableV1::from_slots([1;32],&slots,4096,5).unwrap();
        assert_eq!(table.node_count(),5);
        assert_eq!(NominalSlotTableV1::from_slots([1;32],&slots,table.canonical_body().len()-1,5),Err(E::LimitExceeded));
        let bad=[([2;32],RecordFieldType::Named{name:"글".into()},ResourceValue::List(vec![ResourceValue::SubjectPayloadV1(Arc::new(table))]))];
        assert_eq!(NominalSlotTableV1::from_slots([1;32],&bad,8192,100),Err(E::SubjectPayloadInValue));
    }
    #[test]
    fn r5_nominal_clone_drop_and_nested_preflight_are_stack_safe() {
        std::thread::Builder::new().stack_size(128*1024).spawn(|| {
            let table=Arc::new(NominalSlotTableV1::from_slots([1;32],&[boolean_slot(2)],4096,10).unwrap());
            let mut kind=RecordFieldType::ResolvedNominalV1{category:2,name_type_identity:[1;32]};
            for _ in 0..20_000 {kind=RecordFieldType::Applied{name:"차림".into(),args:vec![kind]};}
            let measured=kind.canonical_measure(1_000_000,20_001).unwrap();assert_eq!(measured.1,20_001);
            assert!(kind.canonical_measure(1_000_000,20_000).is_none());
            let mut value=ResourceValue::NominalValueV1(table);
            for _ in 0..20_000 {value=ResourceValue::List(vec![value]);}
            let copy=value.clone();assert_eq!(value,copy);
            assert!(value.canonical_measure(1_000_000,20_002).is_none());
            assert_eq!(value.canonical_measure(1_000_000,20_003).unwrap().1,20_003);
            drop(copy);drop(value);drop(kind);
        }).unwrap().join().unwrap();
    }
}
