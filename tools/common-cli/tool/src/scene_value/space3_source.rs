//! Adopted finite read-only space3 source producer. Geometry is checked by the
//! existing exact kernel; this module supplies no evaluator, storage or IDs.
use super::space3_geometry::{CheckedCameraBasis3,CheckedFace3};
use ddonirang_core::{Fixed64,UnitDim,SourceSpan};
use ddonirang_lang::runtime::{Value,PlaneElement,SpaceCamera,SpaceScene};
use serde_json::{json,Value as Json};
// Keep the program's numeric value intact. Only the existing R1 renderer
// and its checked geometry need the projected Q31.32 coordinate.
fn scalar(value: &Value, metres: bool) -> Result<Fixed64, String> {
    let unit_error = || "E_SPACE3_UNIT: 자리는 m, 위 벡터와 시야각은 무단위 수여야 합니다".to_owned();
    if metres {
        if let Value::Unit(q) = value {
            return if q.dim == UnitDim::LENGTH { Ok(q.value) } else { Err(unit_error()) };
        }
        let quantity = super::quantity(value).map_err(|_| unit_error())?;
        if quantity.dim() != UnitDim::LENGTH { return Err(unit_error()); }
        return super::display_coordinate(&super::raw_quantity(&quantity));
    }
    match value {
        Value::Fixed64(_) | Value::Rational(_) => super::display_coordinate(value),
        Value::Binary64(n) if n.dim().is_dimensionless() => super::display_coordinate(value),
        Value::ExactNumber(n) if n.dim().is_dimensionless() => super::display_coordinate(value),
        Value::Integer(n) => i64::try_from(n.integer() << Fixed64::FRAC_BITS as usize)
            .map(Fixed64::from_raw_i64)
            .map_err(|_| "E_SCENE_COORDINATE_RANGE: 장면 좌표가 표시할 수 있는 범위를 벗어났습니다".into()),
        _ => Err(unit_error()),
    }
}

fn vector(value:&Value,metres:bool)->Result<[Fixed64;3],String>{
 let Value::List(values)=value else{return Err("E_SPACE3_COORDINATE: 성분3개 차림이 필요합니다".into())};
 let [a,b,c]=values.as_slice() else{return Err("E_SPACE3_COORDINATE: 성분 수는3이어야 합니다".into())};
 Ok([scalar(a, metres)?, scalar(b, metres)?, scalar(c, metres)?])
}
pub(super) fn construct(name:&str,args:&[Value],mut meter:Option<&mut crate::work_cost::WorkCostMeter>)->Option<Result<Value,String>> {
 if !matches!(name,"표준장면.면"|"표준장면.카메라"|"표준장면.입체"){return None}
 Some((||match (name,args){
  ("표준장면.면",[Value::List(points)])=>{
   if let Some(m)=meter.as_deref_mut(){m.charge_element_visits(points.len()).map_err(|e|e.to_string())?;}
   let vertices=points.iter().map(|p|vector(p,true)).collect::<Result<Vec<_>,_>>()?;
   let checked=CheckedFace3::check(vertices,meter)?;
   Ok(Value::SceneElement(PlaneElement::Face3{vertices:checked.source_vertices().to_vec(),source:None}))
  },
  ("표준장면.카메라",[position,look_at,up,Value::String(projection),fov])=>{
   let fov=scalar(fov,false)?;
   if projection!="원근"{return Err("E_SPACE3_PROJECTION_UNSUPPORTED: 첫 공간 R1은 #원근만 지원합니다".into())}
   let checked=CheckedCameraBasis3::check(vector(position,true)?,vector(look_at,true)?,vector(up,false)?,fov,meter)?;
   let (position,look_at,up,fov)=checked.source_values();
   Ok(Value::SceneElement(PlaneElement::Camera3(SpaceCamera{position:*position,look_at:*look_at,up:*up,vertical_fov_degrees:fov,source:None})))
  },
  ("표준장면.입체",[Value::List(elements),Value::SceneElement(PlaneElement::Camera3(camera))])=>{
   if elements.is_empty(){return Err("E_SPACE3_ELEMENT: 첫 공간 R1에는 명시 면이 필요합니다".into())}
   if let Some(m)=meter.as_deref_mut(){m.charge_element_visits(elements.len()).map_err(|e|e.to_string())?;}
   let faces=elements.iter().map(|v|match v{Value::SceneElement(e@PlaneElement::Face3{..})=>Ok(e.clone()),_=>Err("E_SPACE3_ELEMENT: 첫 공간 R1은 checked 면 요소만 받습니다".to_string())}).collect::<Result<Vec<_>,_>>()?;
   Ok(Value::SpaceScene(SpaceScene{elements:faces,camera:camera.clone(),source:None}))
  },
  _=>Err("E_SPACE3_ARGUMENT: 면/카메라/입체의 실제 받는자리와 타입을 확인하세요".into()),
 })())
}
fn raw(point:&[Fixed64;3])->Vec<String>{point.iter().map(|x|x.raw_i64().to_string()).collect()}
fn source(span:Option<&SourceSpan>)->Json{span.map(|s|json!({"path":s.file,"start_line":s.start_line,"start_col":s.start_col,"end_line":s.end_line,"end_col":s.end_col})).unwrap_or(Json::Null)}
pub(super) fn project_face(vertices:&[[Fixed64;3]],span:Option<&SourceSpan>)->Json{
 json!({"kind":"face","vertices":vertices.iter().map(raw).collect::<Vec<_>>(),"source":source(span)})
}
pub(super) fn project_camera(c:&SpaceCamera)->Json{
 json!({"position":raw(&c.position),"look_at":raw(&c.look_at),"up":raw(&c.up),"projection":"perspective","vertical_fov_degrees_raw":c.vertical_fov_degrees.raw_i64().to_string(),"source":source(c.source.as_ref())})
}
pub(super) fn project_scene(s:&SpaceScene)->Json{
 json!({"schema":"ddn.scene_space3_projection.v1","kind":"scene","spatial_profile":"space3","profile":"ddn.scene.space3.metres.perspective.r1","coordinate_encoding":"fixed64_raw_decimal.v1","coordinate_unit":"m","camera":project_camera(&s.camera),"elements":s.elements.iter().map(super::project_element).collect::<Vec<_>>(),"source":source(s.source.as_ref())})
}

#[cfg(test)]
mod tests {
    use super::*;
    use ddonirang_core::exact_unit::ExactUnitValue;
    use num_rational::BigRational;

    fn length(n: i64) -> Value {
        Value::ExactUnit(ExactUnitValue::from_canonical(
            BigRational::from_integer(n.into()), UnitDim::LENGTH,
        ).unwrap())
    }

    #[test]
    fn explicit_metres_and_dimensionless_values_keep_the_r1_projection() {
        let point = Value::List(vec![length(2), length(0), length(-1)]);
        let expected = [2, 0, -1].map(Fixed64::from_i64);
        assert_eq!(vector(&point, true).unwrap(), expected);
        assert!(vector(&point, false).is_err());
        let legacy = Value::Unit(ddonirang_core::UnitValue {
            value: Fixed64::from_i64(2), dim: UnitDim::LENGTH,
        });
        assert_eq!(scalar(&legacy, true).unwrap(), expected[0]);
        let number = Value::Binary64(ddonirang_core::binary64::Binary64Value::from_bits(
            55f64.to_bits(), UnitDim::NONE,
        ).unwrap());
        assert_eq!(scalar(&number, false).unwrap(), Fixed64::from_i64(55));
        assert!(scalar(&number, true).is_err());
        let seconds = Value::ExactUnit(ExactUnitValue::from_canonical(
            BigRational::from_integer(1.into()), UnitDim::TIME,
        ).unwrap());
        assert!(scalar(&seconds, true).is_err());
        assert!(scalar(&seconds, false).is_err());
    }

    #[test]
    fn research_149_face_and_camera_execute_with_explicit_units() {
        let source = r#"보기 := (장면=(요소들=차림[
    (꼭짓점들=차림[차림[2@m,0@m,0@m],차림[-1@m,1@m,0@m],차림[-1@m,-1@m,0@m]]) 표준장면.면
], 카메라=(자리=차림[0@m,-4@m,8@m], 바라봄=차림[0@m,0@m,0@m], 위=차림[0,1,0], 투영=#원근, 시야각=55) 표준장면.카메라) 표준장면.입체) 표준보기.장면."#;
        let run = |s: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            s, "입체.ddn", Some(1), Some("v1-core-v25"),
        );
        run(source).unwrap();
        for bad in [
            source.replace("2@m", "2@s"),
            source.replace("2@m", "2"),
            source.replace("#원근", "#직교"),
            source.replace("시야각=55", "시야각=180"),
            source.replace("위=차림[0,1,0]", "위=차림[0,0,0]"),
        ] {
            assert!(run(&bad).is_err(), "{bad}");
        }
    }
}
