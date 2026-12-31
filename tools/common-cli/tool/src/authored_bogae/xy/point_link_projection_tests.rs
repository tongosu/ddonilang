//! Focused producer checks. Status mutations below are synthetic, not public sparse-source support.
use super::*;
use ddonirang_lang::runtime::PlaneElement;
use ddonirang_lang::stdlib::xy_registration_r1::{checked_descriptor,XyMode};

fn supplied() -> (ddonirang_lang::runtime::XySelection,Value) {
    let source="설정 { 마디수: 3. }. 실행:움직씨 := { }. 채비 { 값 := 0. }. (매마디)마다 { 값 <- 값 + 1. }. (경과:값 * 1@s,위치:값 * 1@m) 내보임.";
    let trace=crate::runtime_surface::run_summary_from_supported_source_profile(source,"xy.ddn",Some(3),Some("v1-core-v25")).unwrap()["public_observation_trace"].clone();
    let axes=super::tests::axes(source,"관찰.경과","관찰.위치").unwrap();
    (axes.into_typed(&checked_descriptor(XyMode::Polyline).unwrap()).unwrap(),trace)
}

#[test]
fn emitted_circle_addresses_preserve_actual_events_across_polyline_elements() {
    let (selection,trace)=supplied();let before=trace.clone();let run=trace["run_id"].as_str().unwrap();
    let (scene,table,links)=crate::deterministic_debug::build_xy_projection_with_point_links(&trace,run,&selection,None).unwrap();
    assert_eq!(links.table_projection_hash,table["projection_hash"].as_str().unwrap());
    assert_eq!(links.points.iter().map(|p|(p.element_index,p.display_event_index)).collect::<Vec<_>>(),vec![(0,0),(2,1),(4,2)]);
    for link in &links.points {assert!(matches!(scene.elements[link.element_index],PlaneElement::Circle{..}));}
    assert_eq!(table["run"]["run_id"],trace["run_id"]);assert_eq!(trace,before);
}

#[test]
fn nonpresent_sample_has_no_point_address_and_same_position_keeps_distinct_events() {
    let (selection,mut trace)=supplied();let run=trace["run_id"].as_str().unwrap().to_owned();
    // Deliberate status mutation: the missing sample must never gain a point.
    let cell=trace["samples"][1]["cells"][0].as_object_mut().unwrap();
    cell.remove("value_canon");cell.remove("value_text");cell.insert("status".into(),serde_json::json!("missing"));cell.insert("reason".into(),serde_json::json!("#원천없음"));
    let (_,_,links)=crate::deterministic_debug::build_xy_projection_with_point_links(&trace,&run,&selection,None).unwrap();
    assert_eq!(links.points.iter().map(|p|p.display_event_index).collect::<Vec<_>>(),vec![0,2]);
    let source="설정 { 마디수: 3. }. 실행:움직씨 := { }. (경과:1@s,위치:4@m) 내보임.";
    let trace=crate::runtime_surface::run_summary_from_supported_source_profile(source,"xy.ddn",Some(3),Some("v1-core-v25")).unwrap()["public_observation_trace"].clone();
    let selection=super::tests::axes(source,"관찰.경과","관찰.위치").unwrap().into_typed(&checked_descriptor(XyMode::Polyline).unwrap()).unwrap();
    let (_,_,links)=crate::deterministic_debug::build_xy_projection_with_point_links(&trace,trace["run_id"].as_str().unwrap(),&selection,None).unwrap();
    assert_eq!(links.points.iter().map(|p|(p.element_index,p.display_event_index)).collect::<Vec<_>>(),vec![(0,0),(1,1),(2,2)]);
}
