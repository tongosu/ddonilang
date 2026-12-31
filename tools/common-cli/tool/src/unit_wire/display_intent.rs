//! Versioned, separate presentation record for exact-number occurrences.
//! Value canonical encodings and world hashes never include this record.
use ddonirang_core::platform::ResourceValue;
use ddonirang_core::nominal::{collect_exact_display_leaves, restore_exact_display_leaves, ExactDisplayPath as Segment};
use ddonirang_core::saved_rational::ExactDisplayIntent;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const SCHEMA: &str = "DDN-DISPLAY-INTENT-V1";
const DOMAIN: &[u8] = b"DDN-DISPLAY-INTENT-V1\0";
const INVALID: &str = "E_DISPLAY_INTENT_RECORD_INVALID";

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Location {
    root: String,
    path: Vec<Segment>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    location: Location,
    value_sha256: String,
    intent: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DisplayIntentRecord {
    schema: String,
    base_checkpoint_identity: String,
    entries: Vec<Entry>,
    sha256: String,
}

fn invalid(reason: &str) -> String { format!("{INVALID}: {reason}") }
fn digest(bytes: &[u8]) -> String { crate::runtime_surface::sha256_hex(bytes) }

fn intent_tag(intent: ExactDisplayIntent) -> Option<u8> {
    match intent {
        ExactDisplayIntent::Neutral => Some(0),
        ExactDisplayIntent::Decimal => Some(1),
        ExactDisplayIntent::Fraction => Some(2),
        ExactDisplayIntent::Legacy => None,
    }
}
fn contains_new_intent(roots: &BTreeMap<String, ResourceValue>) -> bool {
    roots.values().any(|value| collect_exact_display_leaves(value).iter().any(|leaf| intent_tag(leaf.intent).is_some()))
}

impl DisplayIntentRecord {
    fn calculate_hash(&self) -> Result<String, String> {
        let mut material = DOMAIN.to_vec();
        material.extend(serde_json::to_vec(&(&self.schema, &self.base_checkpoint_identity, &self.entries))
            .map_err(|_| invalid("표시 기록을 인코딩할 수 없습니다"))?);
        Ok(digest(&material))
    }

    /// Captures an explicitly selected new-format checkpoint. Its identity must
    /// come from the containing save owner and not from the presentation itself.
    pub(crate) fn capture(base_checkpoint_identity: &str, roots: &BTreeMap<String, ResourceValue>) -> Result<Self, String> {
        let mut entries = Vec::new();
        for (root, value) in roots {
            for leaf in collect_exact_display_leaves(value) {
                let intent = intent_tag(leaf.intent).ok_or_else(|| invalid("기존 판의 표시 의도가 없습니다. 명시적 이관이 필요합니다"))?;
                entries.push(Entry { location: Location { root: root.clone(), path: leaf.path },
                    value_sha256: leaf.value_sha256, intent });
            }
        }
        entries.sort_by(|left, right| left.location.cmp(&right.location));
        if entries.windows(2).any(|pair| pair[0].location == pair[1].location) {
            return Err(invalid("표시 위치가 중복됩니다"));
        }
        let mut record = Self { schema: SCHEMA.into(), base_checkpoint_identity: base_checkpoint_identity.into(), entries, sha256: String::new() };
        record.sha256 = record.calculate_hash()?;
        Ok(record)
    }

    /// All entries, including explicit neutral, must match the admitted saved
    /// values. Do not publish partial mutations if any entry is invalid.
    pub(crate) fn restore(&self, base_checkpoint_identity: &str, roots: &mut BTreeMap<String, ResourceValue>) -> Result<(), String> {
        if self.schema != SCHEMA || self.base_checkpoint_identity != base_checkpoint_identity
            || self.sha256 != self.calculate_hash()? {
            return Err(invalid("표시 기록의 판·확정점·해시가 다릅니다"));
        }
        if self.entries.windows(2).any(|pair| pair[0].location >= pair[1].location) {
            return Err(invalid("표시 위치가 중복되거나 정렬되지 않았습니다"));
        }
        let mut staged = roots.clone();
        let mut entries: BTreeMap<_, _> = self.entries.iter().map(|entry| (&entry.location, entry)).collect();
        for (root, value) in &mut staged {
            let mut leaves = ddonirang_core::nominal::collect_display_leaves(value, |path| {
                entries.contains_key(&Location { root: root.clone(), path: path.to_vec() })
            });
            for leaf in &mut leaves {
                let entry = entries.remove(&Location { root: root.clone(), path: leaf.path.clone() })
                    .ok_or_else(|| invalid("필수 표시 위치가 빠졌습니다. 기존 판이면 명시적 이관이 필요합니다"))?;
                if entry.value_sha256 != leaf.value_sha256 {
                    return Err(invalid("표시 위치의 실제 값과 씨가 다릅니다"));
                }
                leaf.intent = match entry.intent {
                    0 => ExactDisplayIntent::Neutral,
                    1 => ExactDisplayIntent::Decimal,
                    2 => ExactDisplayIntent::Fraction,
                    _ => return Err(invalid("알 수 없는 표시 의도입니다")),
                };
            }
            restore_exact_display_leaves(value, &leaves).map_err(|_| invalid("표시 의도와 실제 씨가 맞지 않습니다"))?;
        }
        if !entries.is_empty() { return Err(invalid("실제 값이 없는 표시 위치가 있습니다")); }
        *roots = staged;
        Ok(())
    }
}

// Registered values in paused locals have canonical bytes, decoded only under
// the original source/custody owner. Keep their presentation beside those
// bytes instead of changing the registered value itself.
const PAUSED_VALUE_MARKER: &[u8] = b"\xffDDN-PAUSED-REGISTERED-DISPLAY\0\x01";

pub(crate) fn seal_paused_registered_value(value: &ResourceValue, canonical: Vec<u8>)
    -> Result<Vec<u8>, crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1> {
    use crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1 as Failure;
    let roots = BTreeMap::from([("value".to_owned(), value.clone())]);
    if !contains_new_intent(&roots) { return Ok(canonical); }
    let record = DisplayIntentRecord::capture(&format!("sha256:{}", digest(&canonical)), &roots)
        .map_err(|_| Failure::InvalidInput)?;
    let record = serde_json::to_vec(&record).map_err(|_| Failure::InvalidInput)?;
    let size = PAUSED_VALUE_MARKER.len().checked_add(4).and_then(|n|n.checked_add(canonical.len()))
        .and_then(|n|n.checked_add(record.len())).ok_or(Failure::LimitExceeded)?;
    let length = u32::try_from(canonical.len()).map_err(|_| Failure::LimitExceeded)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(|_| Failure::LimitExceeded)?;
    bytes.extend_from_slice(PAUSED_VALUE_MARKER);
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(&canonical);
    bytes.extend_from_slice(&record);
    Ok(bytes)
}

pub(crate) fn reopen_paused_registered_value(bytes: &[u8], decode: impl FnOnce(&[u8])
    -> Result<ResourceValue, crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1>)
    -> Result<ResourceValue, crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1> {
    use crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1 as Failure;
    let Some(raw) = bytes.strip_prefix(PAUSED_VALUE_MARKER) else { return decode(bytes); };
    let length = u32::from_be_bytes(raw.get(..4).ok_or(Failure::InvalidInput)?
        .try_into().map_err(|_| Failure::InvalidInput)?) as usize;
    let remainder = raw.get(4..).ok_or(Failure::InvalidInput)?;
    let canonical = remainder.get(..length).ok_or(Failure::InvalidInput)?;
    let record: DisplayIntentRecord = serde_json::from_slice(remainder.get(length..).ok_or(Failure::InvalidInput)?)
        .map_err(|_| Failure::InvalidInput)?;
    let value = decode(canonical)?;
    let mut roots = BTreeMap::from([("value".to_owned(), value)]);
    record.restore(&format!("sha256:{}", digest(canonical)), &mut roots).map_err(|_| Failure::InvalidInput)?;
    roots.remove("value").ok_or(Failure::InvalidInput)
}

/// A frame root contains the exact frame index and original binding name.
/// The base identity is supplied from the complete old-form frame bytes.
pub(super) fn capture_frame_record(base: &str, frames: &[super::resumable_complete_state::FrameLocalValues]) -> Result<Option<DisplayIntentRecord>, String> {
    let mut roots = BTreeMap::new();
    for (index, frame) in frames.iter().enumerate() {
        for (name, value) in frame { roots.insert(format!("{index}:{name}"), value.clone()); }
    }
    let has_new = contains_new_intent(&roots);
    if !has_new { return Ok(None); }
    DisplayIntentRecord::capture(base, &roots).map(Some)
}

pub(super) fn restore_frame_record(base: &str, record: &DisplayIntentRecord,
    frames: &mut [super::resumable_complete_state::FrameLocalValues]) -> Result<(), String> {
    let mut roots = BTreeMap::new();
    for (index, frame) in frames.iter().enumerate() {
        for (name, value) in frame { roots.insert(format!("{index}:{name}"), value.clone()); }
    }
    record.restore(base, &mut roots)?;
    for (index, frame) in frames.iter_mut().enumerate() {
        for (name, value) in frame {
            *value = roots.remove(&format!("{index}:{name}")).ok_or_else(|| invalid("이어가기 표시 위치가 다릅니다"))?;
        }
    }
    Ok(())
}

/// A committed subject presentation record is owned by the same canonical
/// subject values and custody bytes. Its root key is the issued subject ID.
fn subject_record_identity(values: &[u8], custody: &[u8]) -> String {
    let mut bytes = b"DDN-SUBJECT-DISPLAY-INTENT-V1\0".to_vec();
    bytes.extend((values.len() as u64).to_be_bytes());
    bytes.extend(values);
    bytes.extend(custody);
    format!("sha256:{}", digest(&bytes))
}

pub(super) fn capture_subject_record(values: &[u8], custody: &[u8],
    roots: &BTreeMap<String, ResourceValue>) -> Result<Option<Vec<u8>>, String> {
    if !contains_new_intent(roots) { return Ok(None); }
    let record = DisplayIntentRecord::capture(&subject_record_identity(values, custody), roots)?;
    serde_json::to_vec(&record).map(Some).map_err(|_| invalid("임자 표시 기록 직렬화 실패"))
}

pub(super) fn restore_subject_record(values: &[u8], custody: &[u8], record: Option<&[u8]>,
    rows: &mut BTreeMap<[u8;32], super::complete_state_tables::SubjectValueCandidateV1>) -> Result<(), String> {
    let Some(record) = record else { return Ok(()); };
    let record: DisplayIntentRecord = serde_json::from_slice(record)
        .map_err(|_| invalid("임자 표시 기록 형식이 다릅니다"))?;
    let mut roots = rows.iter().map(|(identity,row)| (hex::encode(identity), row.value.clone())).collect();
    record.restore(&subject_record_identity(values, custody), &mut roots)?;
    for (identity,row) in rows {
        row.value = roots.remove(&hex::encode(identity)).ok_or_else(|| invalid("임자 표시 위치가 없습니다"))?;
    }
    Ok(())
}

const SUBJECT_RECORD_FIELD: &str = "subject_display_intents";
const SUBJECT_SCHEMA_SUFFIX: &str = ".subject_display_intent_v1";

fn base_schema(schema: Option<&str>) -> Option<&str> {
    schema.map(|value| value.strip_suffix(SUBJECT_SCHEMA_SUFFIX).unwrap_or(value))
}

/// A subject record requires the complete binary subject/custody admission.
/// A resource-only restore cannot silently discard it.
pub(super) fn subject_record_from_projection(resources: &serde_json::Value) -> Result<Option<Vec<u8>>, String> {
    let required = resources.get("schema").and_then(serde_json::Value::as_str)
        .is_some_and(|schema| schema.ends_with(SUBJECT_SCHEMA_SUFFIX));
    match (required, resources.get(SUBJECT_RECORD_FIELD)) {
        (false, None) => Ok(None),
        (true, Some(value)) => {
            let record: DisplayIntentRecord = serde_json::from_value(value.clone())
                .map_err(|_| invalid("임자 표시 기록 형식이 다릅니다"))?;
            if record.schema != SCHEMA || record.sha256 != record.calculate_hash()? {
                return Err(invalid("임자 표시 기록 판 또는 해시가 다릅니다"));
            }
            serde_json::to_vec(&record).map(Some).map_err(|_| invalid("임자 표시 기록 직렬화 실패"))
        }
        _ => Err(invalid("임자 표시 기록과 저장 자원 판이 다릅니다")),
    }
}

// The resource projection has a distinct version. Old v2 readers reject it;
// the outer artifact still seals the resource bytes and the source/revision.
pub(crate) const RESOURCE_SCHEMA: &str = "ddn.resource_snapshot.v3.display_intent";
pub(crate) const COMPACT_RESOURCE_SCHEMA: &str = "ddn.resource_snapshot.v4.exact_components";
pub(crate) const COMPACT_DISPLAY_SCHEMA: &str = "ddn.resource_snapshot.v5.exact_components.display_intent";
pub(crate) const TYPED_INTEGER_SCHEMA: &str = "ddn.resource_snapshot.v8.exact_components.typed_integer";
pub(crate) const TYPED_INTEGER_DISPLAY_SCHEMA: &str = "ddn.resource_snapshot.v9.exact_components.typed_integer.display_intent";
const RECORD_FIELD: &str = "display_intents";

pub(crate) fn supported_resource_schema(schema: Option<&str>) -> bool {
    matches!(base_schema(schema), Some(super::RESOURCE_SNAPSHOT_SCHEMA_V2 | RESOURCE_SCHEMA | COMPACT_RESOURCE_SCHEMA | COMPACT_DISPLAY_SCHEMA | TYPED_INTEGER_SCHEMA | TYPED_INTEGER_DISPLAY_SCHEMA))
}

pub(crate) fn compact_resource_schema(schema: Option<&str>) -> bool {
    matches!(base_schema(schema), Some(COMPACT_RESOURCE_SCHEMA | COMPACT_DISPLAY_SCHEMA | TYPED_INTEGER_SCHEMA | TYPED_INTEGER_DISPLAY_SCHEMA))
}
pub(crate) fn typed_integer_schema(schema: Option<&str>) -> bool {
    matches!(base_schema(schema), Some(TYPED_INTEGER_SCHEMA | TYPED_INTEGER_DISPLAY_SCHEMA))
}
fn base_resource_identity(resources: &serde_json::Value) -> Result<String, String> {
    let mut base = super::SnapshotJsonOwner::clone_from_value(resources);
    let fields = base.value_mut().as_object_mut().ok_or_else(|| invalid("저장 자원 구조가 없습니다"))?;
    fields.remove(RECORD_FIELD);
    fields.remove(SUBJECT_RECORD_FIELD);
    let current = resources.get("schema").and_then(serde_json::Value::as_str);
    let schema = if typed_integer_schema(current) { TYPED_INTEGER_SCHEMA }
        else if compact_resource_schema(current) { COMPACT_RESOURCE_SCHEMA }
        else { super::RESOURCE_SNAPSHOT_SCHEMA_V2 };
    fields.insert("schema".into(), schema.into());
    Ok(format!("sha256:{}", digest(base.compact_text().as_bytes())))
}

/// Bind the compact exact-value wire to the actual saved world. Presentation
/// remains a separate record and the live logical value projection is unchanged.
pub(crate) fn attach_world_record(snapshot: &mut serde_json::Value, world: &ddonirang_core::platform::NuriWorld,
    plan:Option<&crate::ddn_runtime::SavedTupleRestorePlan>,owner:Option<&crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1>) -> Result<(), String> {
    let roots: BTreeMap<_, _> = world.resource_value_entries().into_iter().collect();
    let has_new = contains_new_intent(&roots);
    let resources = snapshot.get_mut("resources").ok_or_else(|| invalid("저장 자원이 없습니다"))?;
    let mut compact = false;
    let small = plan.map(|plan|plan.small_integer_positions(world)).unwrap_or_default();
    let catalog=owner.and_then(|owner|owner.registration().map(|registration|(owner,registration)))
        .map(|(owner,registration)|registration.saved_nominal_catalog(owner)).transpose()?;
    let contracts=owner.and_then(|owner|owner.registration().map(|registration|(owner,registration)))
        .map(|(owner,registration)|registration.verified_recorded_atom_contracts(owner)).transpose()?.unwrap_or_default();
    let custody=if let (Some(owner),Some(subjects))=(owner,world.subject_world()){
        let issued=crate::project_snapshot_identity::current::issue_saved_project(owner)?;
        super::complete_state_tables::decode_saved_world_custody(&subjects.subject_custody,issued.pesi().as_raw())
            .map_err(|error|invalid(&format!("저장 임자 문맥: {error:?}")))?
    }else{None};
    let references=custody.as_ref().map(crate::subject_reference_owner::SubjectReferenceContextV1::new).transpose()
        .map_err(|error|invalid(&format!("저장 임자 문맥: {error:?}")))?;
    for (name,value) in &roots {
        let positions=small.get(name).cloned().unwrap_or_default();
        let bodies=super::saved_resource_value::project_saved_nominal_bodies(value,catalog.as_ref(),references.as_ref(),&contracts)
            .map_err(|error|invalid(&format!("명목 슬롯 물리 저장: {error:?}")))?;
        if !bodies.is_empty() || !positions.is_empty() || super::contains_compact_exact(value) {
            let values = resources.get_mut("value_det").and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| invalid("저장 자원 값 목록이 없습니다"))?;
            if !values.contains_key(name) { return Err(invalid("저장 세계와 자원 이름이 다릅니다")); }
            let physical=if bodies.is_empty(){super::compact_typed_integer_detjson(value,&positions)?}
            else{super::compact_nominal_detjson(value,&positions,&bodies)?};
            values.insert(name.clone(),physical);
            compact = true;
        }
    }
    for (name,positions) in &small {
        if roots.contains_key(name) { continue; }
        let value=world.get_resource_fixed64(name).ok_or_else(||invalid("바른수 저장 자원이 없습니다"))?;
        let fixed=resources.get_mut("fixed64").and_then(serde_json::Value::as_object_mut)
            .ok_or_else(||invalid("저장 자원 값 목록이 없습니다"))?;
        if fixed.remove(name).is_none() { return Err(invalid("바른수 저장 위치가 다릅니다")); }
        let values=resources.get_mut("value_det").and_then(serde_json::Value::as_object_mut)
            .ok_or_else(||invalid("저장 자원 값 목록이 없습니다"))?;
        if values.insert(name.clone(),super::compact_typed_integer_detjson(&ddonirang_core::platform::ResourceValue::Fixed64(value),positions)?).is_some() {
            return Err(invalid("바른수 저장 위치가 중복됐습니다"));
        }
    }
    let typed = !small.is_empty();
    if typed { resources["schema"] = TYPED_INTEGER_SCHEMA.into(); }
    else if compact { resources["schema"] = COMPACT_RESOURCE_SCHEMA.into(); }
    let schema = if has_new {
        let base = base_resource_identity(resources)?;
        let record = DisplayIntentRecord::capture(&base, &roots)?;
        resources[RECORD_FIELD] = serde_json::to_value(record).map_err(|_| invalid("표시 기록 직렬화 실패"))?;
        if typed { TYPED_INTEGER_DISPLAY_SCHEMA } else if compact { COMPACT_DISPLAY_SCHEMA } else { RESOURCE_SCHEMA }
    } else if typed { TYPED_INTEGER_SCHEMA } else if compact { COMPACT_RESOURCE_SCHEMA } else { super::RESOURCE_SNAPSHOT_SCHEMA_V2 };
    let subject_record = world.subject_world().and_then(|subjects| subjects.subject_display_intents.as_deref());
    let schema = if let Some(bytes) = subject_record {
        let record: DisplayIntentRecord = serde_json::from_slice(bytes)
            .map_err(|_| invalid("임자 표시 기록 형식이 다릅니다"))?;
        resources[SUBJECT_RECORD_FIELD] = serde_json::to_value(record)
            .map_err(|_| invalid("임자 표시 기록 직렬화 실패"))?;
        format!("{schema}{SUBJECT_SCHEMA_SUFFIX}")
    } else {
        if schema == super::RESOURCE_SNAPSHOT_SCHEMA_V2 { return Ok(()); }
        schema.to_owned()
    };
    resources["schema"] = schema.clone().into();
    snapshot["resource_snapshot_schema"] = schema.into();
    super::runtime_checkpoint::bind_snapshot_numeric_profile(snapshot);
    Ok(())
}

pub(super) fn restore_world_record(resources: &serde_json::Value, world: &mut ddonirang_core::platform::NuriWorld) -> Result<(), String> {
    match base_schema(resources.get("schema").and_then(serde_json::Value::as_str)) {
        Some(super::RESOURCE_SNAPSHOT_SCHEMA_V2 | COMPACT_RESOURCE_SCHEMA | TYPED_INTEGER_SCHEMA) if resources.get(RECORD_FIELD).is_none() => return Ok(()),
        Some(RESOURCE_SCHEMA | COMPACT_DISPLAY_SCHEMA | TYPED_INTEGER_DISPLAY_SCHEMA) => {},
        _ => return Err(invalid("저장 자원 판과 표시 기록이 다릅니다")),
    }
    let record: DisplayIntentRecord = serde_json::from_value(resources.get(RECORD_FIELD)
        .ok_or_else(|| invalid("필수 표시 기록이 빠졌습니다"))?.clone())
        .map_err(|_| invalid("표시 기록 형식이 다릅니다"))?;
    let mut roots: BTreeMap<_, _> = world.resource_value_entries().into_iter().collect();
    record.restore(&base_resource_identity(resources)?, &mut roots)?;
    for (name, value) in roots { world.set_resource_value(name, value); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ddonirang_core::saved_rational::NormalizedRationalValueV1;
    use num_rational::BigRational;

    fn half(hint: ExactDisplayIntent) -> ResourceValue {
        ResourceValue::RationalV1(NormalizedRationalValueV1::from_ratio_with_intent(BigRational::new(1.into(), 2.into()), hint))
    }
    fn resources(left: ExactDisplayIntent, right: ExactDisplayIntent) -> BTreeMap<String, ResourceValue> {
        BTreeMap::from([("값".into(), ResourceValue::List(vec![half(left), half(right)]))])
    }
    fn hashes(values: &BTreeMap<String, ResourceValue>) -> Vec<Vec<u8>> {
        values.values().map(|value| { let mut bytes=Vec::new(); value.encode_canon(&mut bytes); bytes }).collect()
    }

    #[test]
    fn nominal_slot_display_occurrence_is_separate_from_canonical_body() {
        use ddonirang_core::nominal::{NominalSlotTableV1,collect_exact_display_leaves};
        use ddonirang_core::platform::RecordFieldType;
        use std::sync::Arc;
        let kind=RecordFieldType::Named {name:"나눔수".into()};
        let make=|first, second| NominalSlotTableV1::from_slots([9;32], &[
            ([1;32],kind.clone(),half(first)), ([2;32],kind.clone(),half(second)),
        ],4096,100).unwrap();
        let table=make(ExactDisplayIntent::Decimal,ExactDisplayIntent::Fraction);
        let old=make(ExactDisplayIntent::Legacy,ExactDisplayIntent::Legacy);
        assert_eq!(table,old);
        assert_eq!(table.canonical_body(),old.canonical_body());
        let roots=BTreeMap::from([("명목".into(),ResourceValue::NominalValueV1(Arc::new(table.clone())))]);
        let record=DisplayIntentRecord::capture("checkpoint",&roots).unwrap();
        assert_eq!(record.entries.len(),2);
        assert_ne!(record.entries[0].location,record.entries[1].location);
        assert_eq!(record.entries[0].value_sha256,record.entries[1].value_sha256);
        let mut reopened=BTreeMap::from([("명목".into(),ResourceValue::NominalValueV1(Arc::new(old.clone())))]);
        record.restore("checkpoint",&mut reopened).unwrap();
        let ResourceValue::NominalValueV1(saved)=&reopened["명목"] else {panic!("nominal")};
        assert_eq!(saved.canonical_body(),table.canonical_body());
        let mut first=half(ExactDisplayIntent::Legacy);
        saved.restore_slot_display(&[1;32],&mut first).unwrap();
        assert_eq!(collect_exact_display_leaves(&first)[0].intent,ExactDisplayIntent::Decimal);
        let mut second=half(ExactDisplayIntent::Legacy);
        saved.restore_slot_display(&[2;32],&mut second).unwrap();
        assert_eq!(collect_exact_display_leaves(&second)[0].intent,ExactDisplayIntent::Fraction);
        let mut corrupt=record.clone();
        corrupt.entries.pop();
        corrupt.sha256=corrupt.calculate_hash().unwrap();
        let original=BTreeMap::from([("명목".into(),ResourceValue::NominalValueV1(Arc::new(old)))]);
        let mut candidate=original.clone();
        assert!(corrupt.restore("checkpoint",&mut candidate).is_err());
        assert_eq!(collect_exact_display_leaves(&candidate["명목"]),collect_exact_display_leaves(&original["명목"]));
    }

    #[test]
    fn paused_registered_value_seals_display_for_subject_and_nominal_carriers() {
        use ddonirang_core::nominal::NominalSlotTableV1;
        use ddonirang_core::platform::RecordFieldType;
        use std::sync::Arc;
        let kind=RecordFieldType::Named {name:"나눔수".into()};
        let make=|a,b| Arc::new(NominalSlotTableV1::from_slots(
            [9;32],&[([1;32],kind.clone(),half(a)),([2;32],kind.clone(),half(b))],4096,100).unwrap());
        for subject in [false,true] {
            let wrap=|table| if subject { ResourceValue::SubjectPayloadV1(table) } else { ResourceValue::NominalValueV1(table) };
            let original=wrap(make(ExactDisplayIntent::Decimal,ExactDisplayIntent::Fraction));
            let old=wrap(make(ExactDisplayIntent::Legacy,ExactDisplayIntent::Legacy));
            let mut canonical=Vec::new(); original.encode_canon(&mut canonical);
            assert_eq!(seal_paused_registered_value(&old,canonical.clone()).unwrap(),canonical);
            let sealed=seal_paused_registered_value(&original,canonical.clone()).unwrap();
            let decode=|bytes:&[u8]| {
                assert_eq!(bytes,canonical);
                Ok(old.clone())
            };
            let reopened=reopen_paused_registered_value(&sealed,decode).unwrap();
            assert_eq!(collect_exact_display_leaves(&reopened),collect_exact_display_leaves(&original));
            assert_eq!(hashes(&BTreeMap::from([("value".into(),reopened)])),vec![canonical.clone()]);
            assert!(reopen_paused_registered_value(&sealed[..sealed.len()-1],decode).is_err());
            let offset=PAUSED_VALUE_MARKER.len()+4+canonical.len();
            let mut corrupt:DisplayIntentRecord=serde_json::from_slice(&sealed[offset..]).unwrap();
            corrupt.entries.pop();
            corrupt.sha256=corrupt.calculate_hash().unwrap();
            let mut missing=sealed[..offset].to_vec(); missing.extend(serde_json::to_vec(&corrupt).unwrap());
            assert!(reopen_paused_registered_value(&missing,decode).is_err());
            let mut wrong=sealed[..offset].to_vec();
            wrong[PAUSED_VALUE_MARKER.len()+4]^=1;
            wrong.extend_from_slice(&sealed[offset..]);
            assert!(reopen_paused_registered_value(&wrong,|_|Ok(old.clone())).is_err());
        }
    }

    #[test]
    fn subject_display_record_rejects_missing_wrong_owner_and_forged_leaves() {
        use ddonirang_core::nominal::NominalSlotTableV1;
        use ddonirang_core::platform::RecordFieldType;
        use std::sync::Arc;
        use super::super::complete_state_tables::SubjectValueCandidateV1;
        let kind=RecordFieldType::Named {name:"나눔수".into()};
        let make=|a,b| ResourceValue::SubjectPayloadV1(Arc::new(NominalSlotTableV1::from_slots(
            [9;32],&[([1;32],kind.clone(),half(a)),([2;32],kind.clone(),half(b))],4096,100).unwrap()));
        let id=[7;32];
        let original=make(ExactDisplayIntent::Decimal,ExactDisplayIntent::Fraction);
        let legacy=make(ExactDisplayIntent::Legacy,ExactDisplayIntent::Legacy);
        let roots=BTreeMap::from([(hex::encode(id),original.clone())]);
        let record=capture_subject_record(b"values",b"custody",&roots).unwrap().unwrap();
        let mut rows=BTreeMap::from([(id,SubjectValueCandidateV1{target_type:vec![9;32],value:legacy.clone()})]);
        assert!(restore_subject_record(b"values",b"different",Some(&record),&mut rows).is_err());
        assert_eq!(collect_exact_display_leaves(&rows[&id].value),collect_exact_display_leaves(&legacy));
        let mut missing:DisplayIntentRecord=serde_json::from_slice(&record).unwrap();
        missing.entries.pop(); missing.sha256=missing.calculate_hash().unwrap();
        assert!(restore_subject_record(b"values",b"custody",Some(&serde_json::to_vec(&missing).unwrap()),&mut rows).is_err());
        assert_eq!(collect_exact_display_leaves(&rows[&id].value),collect_exact_display_leaves(&legacy));
        restore_subject_record(b"values",b"custody",Some(&record),&mut rows).unwrap();
        assert_eq!(collect_exact_display_leaves(&rows[&id].value),collect_exact_display_leaves(&original));
        let mut projection=serde_json::json!({"schema":format!("{}{}",super::super::RESOURCE_SNAPSHOT_SCHEMA_V2,SUBJECT_SCHEMA_SUFFIX)});
        assert!(subject_record_from_projection(&projection).is_err());
        projection[SUBJECT_RECORD_FIELD]=serde_json::from_slice(&record).unwrap();
        assert_eq!(subject_record_from_projection(&projection).unwrap(),Some(record));
        projection["schema"]=super::super::RESOURCE_SNAPSHOT_SCHEMA_V2.into();
        assert!(subject_record_from_projection(&projection).is_err());
    }

    #[test]
    fn promoted_decimal_is_bound_to_its_occurrence_not_its_rational_value() {
        use ddonirang_core::exact_number::ExactNumberValueV1;
        use ddonirang_core::exact_statistics::ExactNumber;
        use std::sync::Arc;

        let plain = ExactNumberValueV1::from_number(
            ExactNumber::from_rational(BigRational::new(1.into(), 2.into())), 4096,
        ).unwrap();
        let mut decimal = ExactNumberValueV1::decode(plain.payload(), 4096).unwrap();
        decimal.mark_decimal_display();
        assert_eq!(decimal.payload(), plain.payload());
        let promoted = ResourceValue::ExactNumberV1(Arc::new(decimal));
        let fraction = ResourceValue::ExactNumberV1(Arc::new(plain));
        let roots = |first| BTreeMap::from([
            ("값".to_owned(), ResourceValue::List(vec![first, fraction.clone()])),
        ]);
        let original = roots(promoted.clone());
        let mut restored = roots(fraction.clone());
        assert_eq!(hashes(&original), hashes(&restored));
        assert!(!contains_new_intent(&restored));
        let record = DisplayIntentRecord::capture("checkpoint", &original).unwrap();
        assert_eq!(record.entries.len(), 1);
        assert_eq!(record.entries[0].location.path, vec![Segment::List(0)]);
        assert_eq!(record.entries[0].intent, 1);
        record.restore("checkpoint", &mut restored).unwrap();
        assert_eq!(hashes(&original), hashes(&restored));
        assert_eq!(collect_exact_display_leaves(&original["값"]), collect_exact_display_leaves(&restored["값"]));
        let mut invalid = record.clone();
        invalid.entries[0].intent = 2;
        invalid.sha256 = invalid.calculate_hash().unwrap();
        let mut unmarked = roots(fraction.clone());
        assert!(invalid.restore("checkpoint", &mut unmarked).is_err());
        assert!(!contains_new_intent(&unmarked));

        let bytes = seal_paused_registered_value(&promoted, vec![1, 2, 3]).unwrap();
        let reopened = reopen_paused_registered_value(&bytes, |raw| {
            assert_eq!(raw, &[1, 2, 3]);
            Ok(fraction.clone())
        }).unwrap();
        assert_eq!(collect_exact_display_leaves(&reopened), collect_exact_display_leaves(&promoted));
    }

    #[test]
    fn display_intent_paused_frames_keep_occurrence_and_seal() {
        let frames = vec![resources(ExactDisplayIntent::Decimal, ExactDisplayIntent::Fraction),
            resources(ExactDisplayIntent::Fraction, ExactDisplayIntent::Decimal)];
        let bytes = super::super::resumable_complete_state::encode_paused_locals_supply_for(&frames, true).unwrap();
        let seal: [u8; 32] = <sha2::Sha256 as sha2::Digest>::digest(&bytes).into();
        let reopened = super::super::resumable_complete_state::check_paused_locals_supply_for(&bytes, &seal, 2, true).unwrap();
        assert_eq!(capture_frame_record("base", &frames).unwrap(), capture_frame_record("base", &reopened).unwrap());
        assert_eq!(super::super::resumable_complete_state::encode_paused_locals_supply_for(&reopened, true).unwrap(), bytes);
        assert!(super::super::resumable_complete_state::check_paused_locals_supply_for(&bytes[..bytes.len()-1], &seal, 2, true).is_err());
        assert!(super::super::resumable_complete_state::check_paused_locals_supply_for(&bytes, &seal, 1, true).is_err());
    }

    #[test]
    fn display_intent_world_snapshot_producer_and_reader() {
        use ddonirang_core::platform::NuriWorld;
        let original = resources(ExactDisplayIntent::Decimal, ExactDisplayIntent::Fraction);
        let mut world = NuriWorld::new();
        for (name, value) in &original { world.set_resource_value(name.clone(), value.clone()); }
        let mut snapshot = serde_json::json!({"resource_snapshot_schema":super::super::RESOURCE_SNAPSHOT_SCHEMA_V2,
            "resources":{"schema":super::super::RESOURCE_SNAPSHOT_SCHEMA_V2,"unit_wire_schema":super::super::UNIT_VALUE_WIRE_SCHEMA_V2,
                "components":[],"next_entity":0,"json":{},"handle":{},"fixed64":{},
                "value_det":{"값":super::super::resource_value_to_detjson(&original["값"])}}});
        attach_world_record(&mut snapshot, &world,None,None).unwrap();
        assert_eq!(snapshot["resources"]["schema"], COMPACT_DISPLAY_SCHEMA);
        assert_eq!(snapshot["resources"]["value_det"]["값"]["type"],"compact_exact_v1");
        use crate::authored_project::{ProjectArtifact, SourceSnapshot, SourceFile};
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="main.ddn", 원문="main.ddn")], 시작=(모듈=앱, 정의=실행)) 얽음."#;
        let source = "값:(나눔수)차림 := 차림[0.5,1/2]. 실행:움직씨 := { 값 보여주기. }.";
        let artifact = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot {
            root_path: Some("root.ddn".into()), entry_path: "main.ddn".into(), files: vec![
                SourceFile { path: "root.ddn".into(), text: root.into() },
                SourceFile { path: "main.ddn".into(), text: source.into() },
            ],
        }, String::new()).unwrap().save().unwrap();
        let owned = crate::project_revision_envelope_supply::admit_fresh_authored_project(artifact.as_bytes()).unwrap();
        let program = crate::ddn_runtime::DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(), ddonirang_lang::ParseMode::Strict, ddonirang_lang::AgeTarget::Age3).unwrap();
        let mut runner = crate::ddn_runtime::DdnRunner::new(program, "실행");
        runner.configure_project_entry("실행").unwrap();
        let plan = runner.saved_tuple_restore_plan().unwrap();
        let mut restored = NuriWorld::new();
        assert!(super::super::restore_world_resources_snapshot(&mut restored, &snapshot["resources"]).is_err());
        super::super::restore_world_resources_with_tuple_plan(&mut restored, &snapshot["resources"], Some(&plan)).unwrap();
        assert_eq!(world.state_hash(), restored.state_hash());
        let values = restored.resource_value_entries().into_iter().collect();
        let expected = DisplayIntentRecord::capture("checkpoint", &original).unwrap();
        assert_eq!(DisplayIntentRecord::capture("checkpoint", &values).unwrap(), expected);
        let mut missing = snapshot["resources"].clone();
        missing.as_object_mut().unwrap().remove(RECORD_FIELD);
        assert!(super::super::restore_world_resources_with_tuple_plan(&mut restored, &missing, Some(&plan)).is_err());
        assert_eq!(world.state_hash(), restored.state_hash());
    }

    #[test]
    fn broad_world_records_require_the_source_schema_for_compact_integer_fields() {
        use crate::authored_project::{ProjectArtifact, SourceSnapshot, SourceFile};
        use ddonirang_core::{Fixed64, platform::{NuriWorld, RecordFieldType, ResourceValue}};
        use std::collections::{BTreeMap, BTreeSet};
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="main.ddn", 원문="main.ddn")], 시작=(모듈=앱, 정의=실행)) 얽음."#;
        let source = r#"(첫:바른수, 넓은:값, 둘:(바른수)차림) 포장:묶음씨 := {}.
            채비 { 묶은:값 := (첫=2,넓은=2000,둘=차림[-2,3]) 포장.
                여러:값 := 차림[((첫=2,넓은=2000,둘=차림[-2,3]) 포장), ((첫=2,넓은=2000,둘=차림[-2,3]) 포장)].
                나머지:값 := "가". }.
            실행:움직씨 := { 묶은 보여주기. 여러 보여주기. 나머지 보여주기. }."#;
        let artifact = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot {
            root_path: Some("root.ddn".into()), entry_path: "main.ddn".into(), files: vec![
                SourceFile { path: "root.ddn".into(), text: root.into() }, SourceFile { path: "main.ddn".into(), text: source.into() },
            ],
        }, String::new()).unwrap().save().unwrap();
        let owned = crate::project_revision_envelope_supply::admit_fresh_authored_project(artifact.as_bytes()).unwrap();
        let program = crate::ddn_runtime::DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(), ddonirang_lang::ParseMode::Strict, ddonirang_lang::AgeTarget::Age3).unwrap();
        let mut runner = crate::ddn_runtime::DdnRunner::new(program, "실행");
        runner.configure_project_entry("실행").unwrap();
        let plan = runner.saved_tuple_restore_plan().unwrap();
        let named = |name: &str| RecordFieldType::Named { name: name.into() };
        let number = |value| ResourceValue::Fixed64(Fixed64::from_i32(value));
        let record = ResourceValue::Record {
            field_types: BTreeMap::from([
                ("넓은".into(), named("값")),
                ("둘".into(), RecordFieldType::Applied { name: "차림".into(), args: vec![named("바른수")] }),
                ("첫".into(), named("바른수")),
            ]),
            fields: BTreeMap::from([
                ("넓은".into(), number(2000)),
                ("둘".into(), ResourceValue::List(vec![number(-2), number(3)])),
                ("첫".into(), number(2)),
            ]),
        };
        let list = ResourceValue::List(vec![record.clone(), record.clone()]);
        let mut world = NuriWorld::new();
        world.set_resource_value("묶은".into(), record.clone());
        world.set_resource_value("여러".into(), list.clone());
        let remaining = ResourceValue::String("가".into());
        world.set_resource_value("나머지".into(), remaining.clone());
        let record_roles = BTreeSet::from([1, 2, 3]);
        let list_roles = BTreeSet::from([1, 2, 3, 5, 6, 7]);
        assert_eq!(plan.small_integer_positions(&world), BTreeMap::from([
            ("묶은".into(), record_roles.clone()), ("여러".into(), list_roles.clone()),
        ]));
        // A broad source slot and a value's own unregistered field schema alone
        // cannot issue an integer storage role.
        let mut foreign = NuriWorld::new();
        foreign.set_resource_value("나머지".into(), ResourceValue::Record {
            field_types: BTreeMap::from([("남의필드".into(), named("바른수"))]),
            fields: BTreeMap::from([("남의필드".into(), number(2))]),
        });
        assert!(plan.small_integer_positions(&foreign).is_empty());
        let mut snapshot = serde_json::json!({"resource_snapshot_schema":super::super::RESOURCE_SNAPSHOT_SCHEMA_V2,
            "resources":{"schema":super::super::RESOURCE_SNAPSHOT_SCHEMA_V2,"unit_wire_schema":super::super::UNIT_VALUE_WIRE_SCHEMA_V2,
                "components":[],"next_entity":0,"json":{},"handle":{},"fixed64":{},"value_det":{
                    "묶은":super::super::resource_value_to_detjson(&record),"여러":super::super::resource_value_to_detjson(&list),
                    "나머지":super::super::resource_value_to_detjson(&remaining)}}});
        attach_world_record(&mut snapshot, &world, Some(&plan), None).unwrap();
        let resources = &snapshot["resources"];
        assert_eq!(resources["value_det"]["묶은"], super::super::compact_typed_integer_detjson(&record, &record_roles).unwrap());
        assert_eq!(resources["value_det"]["여러"], super::super::compact_typed_integer_detjson(&list, &list_roles).unwrap());
        let mut restored = NuriWorld::new();
        super::super::resource_snapshot::restore_world_resources_with_catalog(&mut restored, resources, Some(&plan), None).unwrap();
        assert_eq!(restored.state_hash(), world.state_hash());
        let mut forged = resources.clone();
        forged["value_det"]["묶은"] = super::super::compact_typed_integer_detjson(&record, &BTreeSet::from([0,1,2,3])).unwrap();
        assert!(super::super::resource_snapshot::restore_world_resources_with_catalog(&mut restored, &forged, Some(&plan), None).is_err());
        assert_eq!(restored.state_hash(), world.state_hash());
    }

    #[test]
    fn typed_small_integer_world_save_requires_the_source_owner_and_preserves_logical_lane() {
        use crate::authored_project::{ProjectArtifact, SourceSnapshot, SourceFile};
        use ddonirang_core::{Fixed64,platform::NuriWorld};
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="main.ddn", 원문="main.ddn")], 시작=(모듈=앱, 정의=실행)) 얽음."#;
        let source = "채비 { 작은:바른수 := 2000. 넓은:값 := 2000. 변경:값 := 2000. 거듭제수:값 := 2000. 차림값:값 := 차림[2,-2000]. 정수들:(바른수)차림 := 차림[2,-2000]. }. 실행:움직씨 := { 변경 <- 2000 셈수로. 거듭제수 <- 2000. 차림값 <- 차림[2,-2000]. 작은 보여주기. 넓은 보여주기. 변경 보여주기. 거듭제수 보여주기. 차림값 보여주기. 정수들 보여주기. }.";
        let artifact=ProjectArtifact::create("v1-core-v25".into(),SourceSnapshot {
            root_path:Some("root.ddn".into()),entry_path:"main.ddn".into(),files:vec![
                SourceFile{path:"root.ddn".into(),text:root.into()},SourceFile{path:"main.ddn".into(),text:source.into()},
            ]},String::new()).unwrap().save().unwrap();
        let owned=crate::project_revision_envelope_supply::admit_fresh_authored_project(artifact.as_bytes()).unwrap();
        let program=crate::ddn_runtime::DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(),ddonirang_lang::ParseMode::Strict,ddonirang_lang::AgeTarget::Age3).unwrap();
        let mut runner=crate::ddn_runtime::DdnRunner::new(program,"실행");
        runner.configure_project_entry("실행").unwrap();
        let plan=runner.saved_tuple_restore_plan().unwrap();
        let mut world=NuriWorld::new();let number=Fixed64::from_i32(2000);
        world.set_resource_fixed64("작은".into(),number);world.set_resource_fixed64("넓은".into(),number);world.set_resource_fixed64("변경".into(),number);world.set_resource_fixed64("거듭제수".into(),number);
        use ddonirang_core::platform::ResourceValue;
use ddonirang_core::nominal::{collect_exact_display_leaves, restore_exact_display_leaves, ExactDisplayPath as Segment};
        let list=ResourceValue::List(vec![ResourceValue::Fixed64(Fixed64::from_i32(2)),ResourceValue::Fixed64(Fixed64::from_i32(-2000))]);
        world.set_resource_value("정수들".into(),list.clone());
        world.set_resource_value("차림값".into(),list.clone());
        assert_eq!(plan.small_integer_positions(&world),[("작은".to_owned(),[0].into_iter().collect()),("넓은".to_owned(),[0].into_iter().collect()),("거듭제수".to_owned(),[0].into_iter().collect()),("차림값".to_owned(),[0,1].into_iter().collect()),("정수들".to_owned(),[0,1].into_iter().collect())].into_iter().collect());
        let mut snapshot=serde_json::json!({"resource_snapshot_schema":super::super::RESOURCE_SNAPSHOT_SCHEMA_V2,
            "resources":{"schema":super::super::RESOURCE_SNAPSHOT_SCHEMA_V2,"unit_wire_schema":super::super::UNIT_VALUE_WIRE_SCHEMA_V2,
                "components":[],"next_entity":0,"json":{},"handle":{},"fixed64":{"작은":{"raw_i64":number.raw_i64().to_string()},"넓은":{"raw_i64":number.raw_i64().to_string()},"변경":{"raw_i64":number.raw_i64().to_string()},"거듭제수":{"raw_i64":number.raw_i64().to_string()}},"value_det":{"정수들":super::super::resource_value_to_detjson(&list),"차림값":super::super::resource_value_to_detjson(&list)}}});
        let legacy=snapshot["resources"].clone();
        attach_world_record(&mut snapshot,&world,Some(&plan),None).unwrap();
        let resources=&snapshot["resources"];
        assert_eq!(resources["schema"],TYPED_INTEGER_SCHEMA);
        assert_eq!(resources["value_det"]["작은"],super::super::compact_typed_integer_detjson(&ddonirang_core::platform::ResourceValue::Fixed64(number),&[0].into_iter().collect()).unwrap());
        assert_eq!(resources["value_det"]["정수들"],super::super::compact_typed_integer_detjson(&list,&[0,1].into_iter().collect()).unwrap());
        assert!(resources["fixed64"].get("작은").is_none());
        assert!(resources["fixed64"].get("넓은").is_none());
        assert_eq!(resources["value_det"]["넓은"],resources["value_det"]["작은"]);
        assert_eq!(resources["value_det"]["거듭제수"],resources["value_det"]["작은"]);
        assert_eq!(resources["value_det"]["차림값"],resources["value_det"]["정수들"]);
        assert_eq!(resources["fixed64"]["변경"],legacy["fixed64"]["변경"]);
        let raw=super::super::serialize_resource_snapshot_json(resources);
        let parsed=super::super::parse_snapshot_json(&raw).unwrap();
        let mut restored=NuriWorld::new();
        assert!(super::super::restore_world_resources_snapshot(&mut restored,&parsed).is_err());
        super::super::resource_snapshot::restore_world_resources_with_catalog(&mut restored,&parsed,Some(&plan),None).unwrap();
        assert_eq!(world.state_hash(),restored.state_hash());
        assert_eq!(restored.get_resource_fixed64("작은"),Some(number));
        assert!(restored.get_resource_value("작은").is_none());
        assert!(super::super::resource_snapshot::restore_world_resources_with_catalog(&mut restored,&legacy,Some(&plan),None).is_err());
        let mut forged=resources.clone();
        let payload=forged["value_det"].as_object_mut().unwrap().remove("작은").unwrap();
        forged["fixed64"].as_object_mut().unwrap().remove("변경");
        forged["fixed64"]["작은"]=legacy["fixed64"]["작은"].clone();
        forged["value_det"]["변경"]=payload;
        assert!(super::super::resource_snapshot::restore_world_resources_with_catalog(&mut restored,&forged,Some(&plan),None).is_err());
        assert_eq!(world.state_hash(),restored.state_hash());

        let issued=crate::project_snapshot_identity::current::issue_saved_project(&owned).unwrap();
        let frame=super::super::resumable_complete_state::encode_owned_world_candidate_with_source(&world,issued.pesi().as_raw(),1,&owned,Some(&plan)).unwrap();
        let frame=super::super::check_complete_state_frame_v1(&frame,issued.pesi().as_raw()).unwrap();
        let candidate=super::super::stage_resource_snapshot_with_complete_frame(&parsed,&frame,Some(&plan),None).unwrap();
        assert_eq!(world.state_hash(),candidate.state_hash());
        assert!(super::super::stage_resource_snapshot_with_complete_frame(&forged,&frame,Some(&plan),None).is_err());
        let mut missing_leaf=resources.clone();
        missing_leaf["value_det"]["정수들"]=super::super::compact_typed_integer_detjson(&list,&[0].into_iter().collect()).unwrap();
        assert!(super::super::resource_snapshot::restore_world_resources_with_catalog(&mut restored,&missing_leaf,Some(&plan),None).is_err());
        assert!(super::super::stage_resource_snapshot_with_complete_frame(&missing_leaf,&frame,Some(&plan),None).is_err());
        let mut wrong_type=resources.clone();
        let wrong_list=ResourceValue::List(vec![ResourceValue::Fixed64(Fixed64::from_i32(2)),ResourceValue::String("글".into())]);
        wrong_type["value_det"]["정수들"]=super::super::compact_typed_integer_detjson(&wrong_list,&[0].into_iter().collect()).unwrap();
        assert!(super::super::resource_snapshot::restore_world_resources_with_catalog(&mut restored,&wrong_type,Some(&plan),None).is_err());
        assert_eq!(world.state_hash(),restored.state_hash());
    }

    #[test]
    fn display_intent_roundtrip_and_atomic_rejection() {
        let original = resources(ExactDisplayIntent::Decimal, ExactDisplayIntent::Fraction);
        let old = resources(ExactDisplayIntent::Legacy, ExactDisplayIntent::Legacy);
        let mut restored = old.clone();
        let record = DisplayIntentRecord::capture("checkpoint", &original).unwrap();
        let bytes = serde_json::to_vec(&record).unwrap();
        let parsed: DisplayIntentRecord = serde_json::from_slice(&bytes).unwrap();
        parsed.restore("checkpoint", &mut restored).unwrap();
        assert_eq!(hashes(&original), hashes(&restored));
        assert_eq!(DisplayIntentRecord::capture("checkpoint", &restored).unwrap(), record);
        let other = DisplayIntentRecord::capture("checkpoint", &resources(ExactDisplayIntent::Fraction, ExactDisplayIntent::Decimal)).unwrap();
        assert_ne!(other.sha256, record.sha256);
        assert_eq!(other.entries[0].value_sha256, record.entries[0].value_sha256);
        assert!(DisplayIntentRecord::capture("checkpoint", &old).is_err());

        let mut missing = record.clone(); missing.entries.pop(); missing.sha256 = missing.calculate_hash().unwrap();
        let mut duplicate = record.clone(); duplicate.entries.insert(0, duplicate.entries[0].clone()); duplicate.sha256 = duplicate.calculate_hash().unwrap();
        let mut unknown = record.clone(); unknown.entries[0].intent = 8; unknown.sha256 = unknown.calculate_hash().unwrap();
        let mut forged = record.clone(); forged.entries[1].value_sha256 = "00".repeat(32); forged.sha256 = forged.calculate_hash().unwrap();
        let mut changed = record.clone(); changed.entries[0].intent = 0;
        for invalid in [missing, duplicate, unknown, forged, changed] {
            let mut target = original.clone();
            assert!(invalid.restore("checkpoint", &mut target).is_err());
            assert_eq!(DisplayIntentRecord::capture("checkpoint", &target).unwrap(), record);
        }
        assert!(record.restore("other", &mut restored).is_err());
        let empty = DisplayIntentRecord::capture("checkpoint", &BTreeMap::new()).unwrap();
        assert!(empty.entries.is_empty());
    }
}
