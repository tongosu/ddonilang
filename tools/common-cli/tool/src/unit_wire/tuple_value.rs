//! Approved private tuple_v1 transport. This checks bytes, not source custody.
use ddonirang_core::platform::ResourceValue;
use serde_json::Value;
use sha2::{Digest, Sha256};
pub(super) const FIELDS: [&str; 6] = ["canonical_base64url", "canonical_byte_length", "canonical_sha256", "resource_value_tag", "type", "version"];
const MAX_BYTES: usize = 2_000_000;
fn invalid() -> String { "E_TUPLE_PERSISTENCE_UNBOUND: 위치형 저장 바이트·형식·씨를 검증할 수 없습니다".into() }

pub(super) fn candidate(payload: &Value) -> Result<ResourceValue, String> {
    candidate_with_budget(payload, &mut super::saved_resource_value::ValueDecodeBudget::new(),&[],None,None)
}

pub(super) fn candidate_with_budget(payload: &Value, budget: &mut super::saved_resource_value::ValueDecodeBudget,
    contracts:&[crate::registered_atom_contract::RecordedAtomContract],references:Option<&crate::subject_reference_owner::SubjectReferenceContextV1<'_>>,
    catalog:Option<&crate::authored_project::registration::SavedNominalCatalogV1>) -> Result<ResourceValue, String> {
    candidate_with_world_root(payload,budget,contracts,references,catalog,false).map(|(value,_)|value)
}

pub(super) fn candidate_with_world_root(payload: &Value, budget: &mut super::saved_resource_value::ValueDecodeBudget,
    contracts:&[crate::registered_atom_contract::RecordedAtomContract],references:Option<&crate::subject_reference_owner::SubjectReferenceContextV1<'_>>,
    catalog:Option<&crate::authored_project::registration::SavedNominalCatalogV1>,allow_typed_small:bool) -> Result<(ResourceValue,std::collections::BTreeSet<usize>), String> {
    let obj = payload.as_object().ok_or_else(invalid)?;
    let (kind, tag, code, error): (_, _, _, fn() -> String) = match obj.get("type").and_then(Value::as_str) {
        Some(kind @ ("compact_exact_v1" | "compact_nominal_v2")) => {
            let tag = obj.get("resource_value_tag").and_then(Value::as_str).ok_or_else(invalid)?;
            if tag.len()!=2 || !tag.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) { return Err(invalid()); }
            let code = u8::from_str_radix(tag,16).map_err(|_|invalid())?;
            if !matches!(code,0x18 | 6..=0x0a | 0x0f) && !(kind=="compact_nominal_v2" && code==0x11) { return Err(invalid()); }
            (kind,tag,code,invalid)
        }
        Some("tuple_v1") => ("tuple_v1", "0f", 0x0f, invalid),
        Some("rational_v1") => ("rational_v1", "10", 0x10, invalid),
        Some("exact_number_v1") => ("exact_number_v1", "17", 0x17, invalid),
        Some("integer_v1") => ("integer_v1", "16", 0x16, invalid),
        Some("binary64_v1") => ("binary64_v1", "15",
            ddonirang_core::binary64::Binary64Value::RESOURCE_TAG,
            || "E_BINARY64_SNAPSHOT: 셈수의 정본 바이트를 확인할 수 없습니다".into()),
        Some("exact_unit_v1") => ("exact_unit_v1", "14",
            ddonirang_core::exact_unit::ExactUnitValue::RESOURCE_TAG,
            || "E_EXACT_UNIT_SNAPSHOT: 정확한 단위량의 정본 바이트를 확인할 수 없습니다".into()),
        _ => return Err(invalid()),
    };
    if obj.len() != FIELDS.len() || !obj.keys().map(String::as_str).eq(FIELDS)
        || obj["type"].as_str() != Some(kind)
        || obj["resource_value_tag"].as_str() != Some(tag)
        || !(if kind=="compact_nominal_v2" {obj["version"].as_u64()==Some(2)}else{obj["version"].as_u64()==Some(1) || kind=="exact_number_v1" && obj["version"].as_u64()==Some(2)}) { return Err(error()); }
    let length = obj["canonical_byte_length"].as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(error)?;
    if !(19..=MAX_BYTES).contains(&length) { return Err(error()); }
    let encoded = obj["canonical_base64url"].as_str().ok_or_else(error)?;
    let expected = length.checked_mul(4).and_then(|n| n.checked_add(2)).map(|n| n / 3).ok_or_else(error)?;
    if encoded.len() != expected || encoded.len() % 4 == 1 { return Err(error()); }
    let hash = obj["canonical_sha256"].as_str().ok_or_else(error)?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) { return Err(error()); }
    // Validate the complete alphabet and unused bits before allocating bytes.
    fn digit(byte: u8) -> Option<u8> { match byte {
        b'A'..=b'Z' => Some(byte-b'A'), b'a'..=b'z' => Some(byte-b'a'+26), b'0'..=b'9' => Some(byte-b'0'+52), b'-' => Some(62), b'_' => Some(63), _ => None,
    } }
    if !encoded.bytes().all(|b| digit(b).is_some()) { return Err(error()); }
    let last = digit(*encoded.as_bytes().last().ok_or_else(error)?).ok_or_else(error)?;
    if (encoded.len()%4==2 && last&15!=0) || (encoded.len()%4==3 && last&3!=0) { return Err(error()); }
    let mut bytes = Vec::new(); bytes.try_reserve_exact(length).map_err(|_| error())?;
    let (mut bits, mut count) = (0u32, 0u32);
    for byte in encoded.bytes() {
        bits = (bits << 6) | u32::from(digit(byte).ok_or_else(error)?); count += 6;
        if count >= 8 { count -= 8; bytes.push((bits >> count) as u8); bits &= (1 << count) - 1; }
    }
    if bytes.first().copied() != Some(code) || bytes.len() != length || hex::encode(Sha256::digest(&bytes)) != hash { return Err(error()); }
    let (value,small) = if kind=="compact_nominal_v2" {
        super::saved_resource_value::decode_compact_nominal_world_resource(&bytes,budget,contracts,references,catalog,allow_typed_small)
            .and_then(|(value,positions,nominal)|if nominal {Ok((value,positions))}else{value.drop_stack_safe();Err(crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1::InvalidInput)})
    } else if kind == "compact_exact_v1" && allow_typed_small {
        super::saved_resource_value::decode_compact_world_resource_with_catalog(&bytes,budget,contracts,references,catalog)
    } else if kind == "compact_exact_v1" {
        super::saved_resource_value::decode_compact_saved_resource_value_with_catalog(&bytes,budget,contracts,references,catalog,false).map(|value|(value,Default::default()))
    } else {
        super::saved_resource_value::decode_saved_resource_value_with_catalog(&bytes,budget,contracts,references,catalog,false).map(|value|(value,Default::default()))
    }.map_err(|failure| match failure {
        crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1::LimitExceeded =>
            format!("{} 저장 검증의 작업량 또는 크기 한도를 넘었습니다. 마지막으로 검증한 저장본을 확인하세요.", error()),
        _ => error(),
    })?;
    let projection = if kind=="compact_nominal_v2" {super::compact_nominal_projection(&bytes)} else if kind == "compact_exact_v1" {
        super::compact_typed_integer_detjson(&value,&small)?
    }
        else { super::resource_value_to_detjson(&value) };
    if projection != *payload { return Err(error()); }
    Ok((value,small))
}

pub(crate) fn contains_tuple(root: &ResourceValue) -> bool {
    contains_source_bound_value(root, false)
}

pub(crate) fn requires_source_type(root: &ResourceValue) -> bool {
    contains_source_bound_value(root, true)
}

/// The saved form of `exact_only_in_entries`: each entry, each 정확수 and each
/// 나눔수 carries its own kind.
pub(crate) fn exact_only_in_entries(root: &ResourceValue) -> bool {
    let mut pending = vec![(root, false)];
    while let Some((value, entry)) = pending.pop() { match value {
        ResourceValue::Tuple { .. } => return false,
        ResourceValue::IntegerV1(_) if !entry => return false,
        ResourceValue::List(items) => pending.extend(items.iter().map(|item| (item, entry))),
        ResourceValue::Set(items) => pending.extend(items.values().map(|item| (item, entry))),
        // A 묶음 written without a 묶음씨 has no kinds either, like a 짝맞춤.
        ResourceValue::Record { fields, .. } => pending.extend(fields.values().map(|item| (item, entry || value.is_untyped_pack()))),
        ResourceValue::Map(items) => for item in items.values() { pending.push((&item.key, true)); pending.push((&item.value, true)); },
        _ => {},
    } }
    true
}

fn contains_source_bound_value(root: &ResourceValue, rational:bool) -> bool {
    let mut pending = vec![root];
    while let Some(value) = pending.pop() { match value {
        ResourceValue::Tuple { .. } => return true,
        ResourceValue::RationalV1(_) | ResourceValue::IntegerV1(_) | ResourceValue::ExactNumberV1(_) if rational => return true,
        ResourceValue::List(items) => pending.extend(items.iter()),
        ResourceValue::Set(items) => pending.extend(items.values()),
        ResourceValue::Record { fields, .. } => pending.extend(fields.values()),
        ResourceValue::Map(items) => for item in items.values() { pending.push(&item.key); pending.push(&item.value); },
        _ => {},
    } }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use ddonirang_core::platform::RecordFieldType as R;

    #[test]
    fn n1_rational_transport_is_strict_and_source_less_candidate_is_not_admitted() {
        let numeric=ddonirang_core::saved_rational::NormalizedRationalValueV1::from_parts(1.into(),3.into()).unwrap();
        let value=ResourceValue::RationalV1(numeric);
        let det=super::super::resource_value_to_detjson(&value);
        assert_eq!(det["resource_value_tag"],"10");assert_eq!(det["type"],"rational_v1");
        let raw=det.to_string();
        let outer=serde_json::json!({"value_det":{"정확":det.clone()}});
        let mut pretty=Vec::new();super::super::write_pretty_json(&mut pretty,&outer).unwrap();
        let pretty=String::from_utf8(pretty).unwrap();assert!(pretty.contains(&raw));
        assert_eq!(*super::super::parse_snapshot_json(&pretty).unwrap(),outer);
        let parsed=super::super::parse_snapshot_json(&raw).unwrap();
        assert_eq!(candidate(&parsed).unwrap(),value);
        assert!(super::super::resource_value_from_detjson(&parsed).is_err(),"no source/type custody from bytes alone");
        for (field,bad) in [("version",serde_json::json!("1")),("version",serde_json::json!(1.0)),
            ("version",serde_json::json!(true)),("resource_value_tag",serde_json::json!("0f")),
            ("canonical_sha256",serde_json::json!("7022E00436F7ED8AA070FBCC7C8F1DFD32A02A96A02A6B152D1A371D2E3D7FA6"))] {
            let mut wrong=det.clone();wrong[field]=bad;assert!(candidate(&wrong).is_err(),"{field}");
        }
        let reversed=raw.replacen("{\"canonical_base64url\":","{\"unknown\":0,\"canonical_base64url\":",1);
        assert!(super::super::parse_snapshot_json(&reversed).is_err());
        assert!(super::super::parse_snapshot_json(&(" ".to_owned()+&raw)).is_err());
        let tuple=ResourceValue::Tuple{element_types:vec![R::Named{name:"나눔수".into()}],items:vec![value]};
        let mut bytes=Vec::new();tuple.encode_canon(&mut bytes);
        assert_eq!(super::super::saved_resource_value::decode_saved_resource_value(&bytes).unwrap(),tuple);
    }

    #[test]
    fn vc13_tuple_materialization_budget_is_shared_across_resource_rows() {
        let n = 16_000_000 / std::mem::size_of::<ResourceValue>() / 4;
        let value = ResourceValue::Tuple {
            element_types: vec![R::Applied { name: "차림".into(), args: vec![R::Named { name: "참거짓".into() }] }],
            items: vec![ResourceValue::List(vec![ResourceValue::Bool(true); n])],
        };
        let det = super::super::resource_value_to_detjson(&value);
        let mut snapshot = serde_json::json!({"schema":super::super::RESOURCE_SNAPSHOT_SCHEMA_V2,
            "unit_wire_schema":super::super::UNIT_VALUE_WIRE_SCHEMA_V2,
            "components":[],"next_entity":0,"json":{},"handle":{},"fixed64":{},"value_det":{"a":det}});
        super::super::resource_snapshot::check_resource_snapshot_structure(&snapshot).unwrap();
        snapshot["value_det"]["b"] = snapshot["value_det"]["a"].clone();
        snapshot["value_det"]["c"] = snapshot["value_det"]["a"].clone();
        assert!(snapshot.to_string().len() < MAX_BYTES, "outer byte cap alone cannot prove materialization budget");
        assert!(super::super::resource_snapshot::check_resource_snapshot_structure(&snapshot).is_err(),
            "per-row budget reset must not amplify a legal small carrier into an over-budget world");
    }

    #[test]
    fn vc13_tuple_pretty_output_keeps_only_the_carrier_leaf_compact() {
        let value = ResourceValue::Tuple { element_types: Vec::new(), items: Vec::new() };
        let det = super::super::resource_value_to_detjson(&value);
        let payload = serde_json::json!({"value_det":{"빈묶음":det},"other":[1,2]});
        let mut pretty = Vec::new(); super::super::write_pretty_json(&mut pretty, &payload).unwrap();
        let pretty = String::from_utf8(pretty).unwrap();
        assert!(pretty.contains(&det.to_string()));
        assert_eq!(*super::super::parse_snapshot_json(&pretty).unwrap(), payload);
    }

    #[test]
    fn vc13_tuple_fixed_design_bytes8_negative27_alias_open_and_legacy_bytes5() {
        // Historical proposal headers are retained in this JSON-equivalent
        // UTF-8/LF fixture copy; later Owner assignment authorizes constants.
        // These expectations come from the fixed design, not product output.
        let fixture: Value = serde_json::from_str(include_str!("../../tests/fixtures/vc13_tuple_approved_carrier_vectors.json")).unwrap();
        for row in fixture["positives"].as_array().unwrap() {
            let id = row["id"].as_str().unwrap();
            let bytes = hex::decode(row["canonical_hex"].as_str().unwrap()).unwrap();
            assert_eq!(hex::encode(Sha256::digest(&bytes)), row["canonical_sha256"], "{id}");
            let value = super::super::saved_resource_value::decode_saved_resource_value(&bytes).unwrap_or_else(|e| panic!("{id}: {e:?}"));
            let det = super::super::resource_value_to_detjson(&value).to_string();
            assert_eq!(det, row["value_det_utf8"], "{id}");
            let parsed = super::super::parse_snapshot_json(&det).unwrap();
            assert_eq!(candidate(&parsed).unwrap(), value, "{id}");
            // Self-consistent bytes alone must still fail source-less restore.
            assert!(super::super::resource_value_from_detjson(&parsed).is_err(), "{id}");
            let mut patch = ddonirang_core::platform::Patch::default();
            patch.ops.push(ddonirang_core::platform::PatchOp::SetResourceValue { tag: "검사".into(), value });
            let commit = ddonirang_core::commit_canon::canonical_patch_ops_text(&patch);
            assert!(commit.contains(row["commit_utf8"].as_str().unwrap()), "{id}: {commit}");
        }
        let mut negative_count = 0;
        let mut open_alias_count = 0;
        for row in fixture["negative_vectors"].as_array().unwrap() {
            let id = row["id"].as_str().unwrap();
            let bytes = hex::decode(row["hex"].as_str().unwrap()).unwrap();
            if id == "alias_type" {
                // The reference model rejects Named 수, but the existing
                // language type owner preserves/adopts it. Do not invent a
                // codec ban or call this unresolved vector a product PASS.
                let current = ddonirang_lang::runtime::record_type_identity(
                    &ddonirang_lang::TypeRef::Named("수".into()), &ddonirang_lang::runtime::RecordSchemas::new()).unwrap();
                assert_eq!(current, R::Named { name: "수".into() });
                open_alias_count += 1;
                continue;
            }
            let rejected = if row["kind"] == "det" {
                super::super::parse_snapshot_json(std::str::from_utf8(&bytes).unwrap()).is_err()
            } else {
                match super::super::saved_resource_value::decode_saved_resource_value(&bytes) {
                    Err(_) => true,
                    Ok(value) if !matches!(&value, ResourceValue::Tuple { .. }) => true,
                    Ok(value) if !row["source_type_expected"].is_null() => {
                        // Explicit fixed source-layout expectation, not inferred
                        // from the swapped value's own declared type bytes.
                        let expected = R::Tuple { items: vec![R::Named { name: "셈수".into() }, R::Named { name: "글".into() }, R::Named { name: "참거짓".into() }] };
                        super::super::saved_resource_value::check_saved_type(&value, &expected).is_err()
                    }
                    Ok(_) => false,
                }
            };
            assert!(rejected, "{id}"); negative_count += 1;
        }
        assert_eq!(negative_count, 27);
        assert_eq!(open_alias_count, 1);
        for row in fixture["compatibility_reference_bytes"].as_array().unwrap() {
            let bytes = hex::decode(row["hex"].as_str().unwrap()).unwrap();
            let value = super::super::saved_resource_value::decode_saved_resource_value(&bytes).unwrap();
            let mut encoded = Vec::new(); value.encode_canon(&mut encoded);
            assert_eq!(bytes, encoded, "{}", row["name"]);
        }
        assert_eq!(fixture["positives"].as_array().unwrap().len(), 8);
        assert_eq!(fixture["compatibility_reference_bytes"].as_array().unwrap().len(), 5);
    }
}
