//! RD-538 subset: exact typed circle/text/plane/view construction.
//! Coordinate/range payload uses existing two-number collections; no unit
//! coercion, fitting, camera inference or fallback geometry.
pub(crate) mod space3_geometry;
mod space3_source;
use ddonirang_core::Fixed64;
use ddonirang_lang::runtime::{PlaneElement, PlaneScene, Value, ViewValue};
use serde_json::{json, Value as Json};
use num_bigint::BigInt;
use num_traits::Zero;

struct GeometryMath<'a> {meter: Option<&'a mut crate::work_cost::WorkCostMeter>}
impl GeometryMath<'_> {
    fn operation(&mut self,a:&BigInt,b:&BigInt,op:char)->Result<BigInt,String> {
        let result=match op {'+'=>a+b,'-'=>a-b,'*'=>a*b,_=>unreachable!()};
        if let Some(meter)=self.meter.as_deref_mut() {
            meter.charge_bigint_rational_primitive(&[a,b],&[&result]).map_err(|error|error.to_string())?;
        }
        Ok(result)
    }
}

fn orientation(a: &[Fixed64;2], b: &[Fixed64;2], c: &[Fixed64;2],math:&mut GeometryMath<'_>) -> Result<BigInt,String> {
    let raw = |value: Fixed64| BigInt::from(value.raw_i64());
    let dx=math.operation(&raw(b[0]),&raw(a[0]),'-')?;
    let dy=math.operation(&raw(b[1]),&raw(a[1]),'-')?;
    let ex=math.operation(&raw(c[0]),&raw(a[0]),'-')?;
    let ey=math.operation(&raw(c[1]),&raw(a[1]),'-')?;
    let first=math.operation(&dx,&ey,'*')?;
    let second=math.operation(&dy,&ex,'*')?;
    math.operation(&first,&second,'-')
}
fn on_segment(a: &[Fixed64;2], b: &[Fixed64;2], c: &[Fixed64;2],math:&mut GeometryMath<'_>) -> Result<bool,String> {
    // F5-GA[SCENE_AXES]: All three points are length-two Rust arrays and axis ranges only over 0..2.
    Ok(orientation(a,b,c,math)?.is_zero() && (0..2).all(|axis|
        a[axis].min(b[axis]) <= c[axis] && c[axis] <= a[axis].max(b[axis])))
}
fn segments_intersect(a: &[Fixed64;2], b: &[Fixed64;2], c: &[Fixed64;2], d: &[Fixed64;2],math:&mut GeometryMath<'_>) -> Result<bool,String> {
    let (ab_c,ab_d,cd_a,cd_b)=(orientation(a,b,c,math)?,orientation(a,b,d,math)?,orientation(c,d,a,math)?,orientation(c,d,b,math)?);
    Ok((ab_c.sign()!=ab_d.sign() && !ab_c.is_zero() && !ab_d.is_zero()
        && cd_a.sign()!=cd_b.sign() && !cd_a.is_zero() && !cd_b.is_zero())
        || on_segment(a,b,c,math)? || on_segment(a,b,d,math)? || on_segment(c,d,a,math)? || on_segment(c,d,b,math)?)
}
fn polygon(vertices: &[Value],math:&mut GeometryMath<'_>) -> Result<PlaneElement,String> {
    // F5-GA[SCENE_VERTICES]: Rejecting len<3 precedes modular indexing; immutable points and bounded i/j loops keep successors and modulo results in range.
    let points=vertices.iter().map(pair).collect::<Result<Vec<_>,_>>()?;
    let invalid=||"E_SCENE_GEOMETRY: 다각형은 서로 다른 꼭짓점 셋 이상과 단순한 넓이 있는 도형이어야 합니다".to_string();
    if points.len()<3 {return Err(invalid());}
    let mut area=BigInt::zero();
    for i in 0..points.len() {
        let a=&points[i]; let b=&points[(i+1)%points.len()];
        let first=math.operation(&BigInt::from(a[0].raw_i64()),&BigInt::from(b[1].raw_i64()),'*')?;
        let second=math.operation(&BigInt::from(a[1].raw_i64()),&BigInt::from(b[0].raw_i64()),'*')?;
        let term=math.operation(&first,&second,'-')?;
        area=math.operation(&area,&term,'+')?;
        for j in i+1..points.len() {
            if points[i]==points[j] {return Err(invalid());}
            // Adjacent edges share only their common vertex. A fold-back is
            // invalid even when a separate part gives the polygon nonzero area.
            if j==i+1 {
                let c=&points[(j+1)%points.len()];
                if on_segment(a,b,c,math)? || on_segment(b,c,a,math)? {return Err(invalid());}
            } else if i==0 && j==points.len()-1 {
                let c=&points[j];
                if on_segment(c,a,b,math)? || on_segment(a,b,c,math)? {return Err(invalid());}
            } else if segments_intersect(a,b,&points[j],&points[(j+1)%points.len()],math)? {return Err(invalid());}
        }
    }
    if area.is_zero() {return Err(invalid());}
    Ok(PlaneElement::Polygon{vertices:points})
}

/// Read a unitless 정확수 as 수 at one place. The exact value keeps its kind.
pub(crate) fn exact_number_to_fixed64(value: &ddonirang_core::exact_number::RuntimeExactNumber) -> Option<Fixed64> {
    if !value.dim().is_dimensionless() { return None; }
    let bits = value.number().nearest_binary64_bits(|_, _| Ok::<(), std::convert::Infallible>(())).ok()?.ok()?;
    let nearest = ddonirang_core::binary64::Binary64Value::from_bits(bits, ddonirang_core::UnitDim::NONE).ok()?;
    ddonirang_numeric::round_scaled_ratio_to_i64(&nearest.exact_ratio(), Fixed64::ONE_RAW as u64).map(Fixed64::from_raw_i64)
}

fn display_coordinate(value: &Value) -> Result<Fixed64, String> {
    match value {
        Value::Fixed64(value) => Ok(*value),
        Value::Binary64(value) if value.dim().is_dimensionless() => {
            // A scene stores its existing renderer coordinates in Q31.32.
            // Project the explicitly approximate value without changing its
            // type or precision in the program or its stored world. A value
            // smaller than the renderer can hold is drawn at zero.
            let raw = ddonirang_numeric::round_scaled_ratio_to_i64(
                &value.exact_ratio(),
                Fixed64::ONE_RAW as u64,
            ).ok_or("E_SCENE_COORDINATE_RANGE: 장면 좌표가 표시할 수 있는 범위를 벗어났습니다")?;
            Ok(Fixed64::from_raw_i64(raw))
        }
        // An exact value is projected here only and keeps its own kind. The
        // quotient truncates like the 셈수 division that used to supply it.
        Value::Rational(value) => i64::try_from((value.ratio().numer() << Fixed64::FRAC_BITS as usize) / value.ratio().denom())
            .map(Fixed64::from_raw_i64)
            .map_err(|_| "E_SCENE_COORDINATE_RANGE: 장면 좌표가 표시할 수 있는 범위를 벗어났습니다".into()),
        Value::ExactNumber(value) => exact_number_to_fixed64(value)
            .ok_or_else(|| "E_SCENE_COORDINATE_RANGE: 장면 좌표가 표시할 수 있는 범위를 벗어났습니다".into()),
        _ => Err("E_SCENE_COORDINATE: 유한한 무단위 바른수 또는 셈수가 필요합니다".into()),
    }
}

/// A positive radius below the renderer's smallest step is drawn at that step,
/// so a shrinking circle does not stop the program. Zero stays refused.
fn display_radius(value: &Value) -> Result<Fixed64, String> {
    let radius = display_coordinate(value)?;
    let positive = radius == Fixed64::ZERO && match value {
        Value::Binary64(value) => value.exact_ratio() > num_rational::BigRational::from_integer(0.into()),
        Value::Rational(value) => value.ratio() > &num_rational::BigRational::from_integer(0.into()),
        _ => false,
    };
    Ok(if positive { Fixed64::from_raw_i64(1) } else { radius })
}

fn pair(value: &Value) -> Result<[Fixed64; 2], String> {
    let Value::List(values) = value else {
        return Err("E_SCENE_COORDINATE: 두 수의 차림이 필요합니다".into());
    };
    let [a, b] = values.as_slice() else {
        return Err("E_SCENE_COORDINATE: 차원 2의 유한 무단위 수 차림이 필요합니다".into());
    };
    Ok([display_coordinate(a)?, display_coordinate(b)?])
}

pub fn clone_visits(value: &Value) -> usize {
    match value {
        Value::SceneElement(PlaneElement::Measured { coordinates, .. }) => coordinates.len(),
        Value::SceneElement(PlaneElement::Polygon{vertices}) => vertices.len(),
        Value::SceneElement(PlaneElement::Face3{vertices,..}) => vertices.len()*3,
        Value::SceneElement(PlaneElement::Camera3(_)) => 9,
        Value::Scene(scene) => scene_clone_visits(scene),
        Value::SpaceScene(scene)=>scene.elements.len()+scene.elements.iter().map(|e|match e {PlaneElement::Face3{vertices,..}=>vertices.len(),_=>0}).sum::<usize>(),
        Value::View(view) => view_clone_visits(view),
        Value::List(items) => items.iter().map(clone_visits).sum(),
        Value::Pack(fields) | Value::Set(fields) => fields.values().map(clone_visits).sum(),
        Value::Map(entries) => entries.values().map(|entry| clone_visits(&entry.key) + clone_visits(&entry.value)).sum(),
        _ => 0,
    }
}
fn scene_clone_visits(scene:&PlaneScene)->usize {
    let bounds = if scene.measured_bounds.is_some() { 4 } else { 0 };
    bounds + scene.elements.iter().map(|element|match element {
        PlaneElement::Measured { coordinates, .. } => 1 + coordinates.len(),
        PlaneElement::Polygon{vertices}=>1+vertices.len(),_=>1}).sum::<usize>()
}
pub fn view_clone_visits(view:&ViewValue)->usize {
    match view {ViewValue::Scene(scene)=>scene_clone_visits(scene),ViewValue::SpaceScene(scene)=>scene.elements.len()+scene.elements.iter().map(|e|match e {PlaneElement::Face3{vertices,..}=>vertices.len(),_=>0}).sum::<usize>(),ViewValue::ResultTable=>0,
        ViewValue::SelectedResultTable(selection)=>selection.columns().len(),
        ViewValue::SelectedXy(_) | ViewValue::SelectedBar(_)=>2,
        ViewValue::Timed {view,..}=>view_clone_visits(view)}
}

/// Internal producer path: callers need an actual source-bound material and
/// must revalidate current source. This does not enable the public image role.
pub(crate) fn construct_static_png_image(
    bound:&crate::authored_bogae::xy::binary_assets::SourceBoundStaticPng<'_>,
    source_path:&str, capture:&crate::source_snapshot_admission::SourceCapture,
    horizontal:&Value, vertical:&Value) -> Result<Value,String> {
    if !bound.matches_current_source(source_path,capture) {
        return Err("E_STATIC_PNG_SOURCE: 실제 원문 고정본이 다릅니다".into());
    }
    let horizontal=pair(horizontal)?;let vertical=pair(vertical)?;
    if horizontal[0]>=horizontal[1] || vertical[0]>=vertical[1] {
        return Err("E_STATIC_PNG_BOUNDS: 그림 범위는 유한 증가 구간이어야 합니다".into());
    }
    Ok(Value::SceneElement(PlaneElement::Image {selection:bound.image_selection()?,horizontal,vertical}))
}

// Values already use the core canonical scale: 3@cm has magnitude 3/100 and dimension m.
// Keep the full source coefficients beside the renderer's Q31.32 geometry.
type Quantity = ddonirang_core::exact_unit::ExactUnitValue;
type Bounds = [[Quantity; 2]; 2];

fn measured(value: &Value) -> bool {
    match value {
        Value::ExactUnit(_) | Value::Unit(_) => true,
        Value::Binary64(n) => !n.dim().is_dimensionless(),
        Value::ExactNumber(n) => !n.dim().is_dimensionless(),
        Value::List(items) => items.iter().any(measured),
        _ => false,
    }
}

fn quantity(value: &Value) -> Result<Quantity, String> {
    let (magnitude, dimension) = match value {
        Value::ExactUnit(n) => return Ok(n.clone()),
        Value::Unit(n) => (num_rational::BigRational::new(
            n.value.raw_i64().into(), Fixed64::ONE_RAW.into()), n.dim),
        Value::Binary64(n) => (n.exact_ratio(), n.dim()),
        Value::ExactNumber(n) => (n.number().to_rational()
            .map_err(|_| "E_SCENE_UNIT: 단위가 있는 좌표는 유리수로 적으세요")?, n.dim()),
        _ => return Err("E_SCENE_UNIT: 축과 자리에는 모두 단위를 붙이세요. 예: 3@m".into()),
    };
    Quantity::from_canonical(magnitude, dimension)
        .map_err(|_| "E_SCENE_UNIT: 단위가 있는 자리의 값을 확인하세요".into())
}

fn quantity_pair(value: &Value) -> Result<[Quantity; 2], String> {
    if let Value::List(items) = value {
        if let [x, y] = items.as_slice() { return Ok([quantity(x)?, quantity(y)?]); }
    }
    Err("E_SCENE_UNIT: 두 좌표에 각각 단위를 붙이세요".into())
}

fn incompatible_unit(actual: &Quantity, expected: &Quantity) -> bool {
    actual.dim().is_dimensionless() || actual.dim() != expected.dim()
}

fn check_axis(actual: &Quantity, expected: &Quantity, axis: &str) -> Result<(), String> {
    if incompatible_unit(actual, expected) {
        return Err(format!("E_SCENE_UNIT: {axis} 축의 단위는 {}입니다. 자리의 단위 {}와 맞지 않습니다. 같은 차원의 단위를 쓰세요",
            expected.dim().format(), actual.dim().format()));
    }
    Ok(())
}

fn raw_quantity(n: &Quantity) -> Value {
    let saved = n.saved_magnitude();
    Value::Rational(saved.with_display_intent(saved.display_intent()))
}
fn raw_position(pair: &[Quantity]) -> Value { Value::List(pair.iter().map(raw_quantity).collect()) }

pub(crate) fn measured_element(name: &str, coordinates: Vec<Quantity>, content: Option<String>,
    meter: Option<&mut crate::work_cost::WorkCostMeter>) -> Result<PlaneElement, String>
{
    let points = match (name, coordinates.len(), content.as_ref()) {
        ("표준장면.원", 3, None) => 2,
        ("표준장면.선분", 4, None) => 4,
        ("표준장면.글", 2, Some(_)) => 2,
        ("표준장면.다각형", n, None) if n >= 6 && n % 2 == 0 => n,
        _ => return Err("E_SCENE_UNIT: 그림의 좌표 수가 맞지 않습니다".into()),
    };
    for pair in coordinates[..points].chunks_exact(2) {
        check_axis(&pair[0], &coordinates[0], "가로")?;
        check_axis(&pair[1], &coordinates[1], "세로")?;
    }
    let args = match name {
        "표준장면.원" => {
            // The circle has no plane axes yet. Compare its radius with
            // both center coordinates in the same order as before.
            let radius = &coordinates[2];
            for center in &coordinates[..2] {
                if incompatible_unit(radius, center) {
                    return Err(format!(
                        "E_SCENE_UNIT: 반지름의 단위({})와 중심의 단위({})가 다릅니다. 같은 차원의 단위를 쓰세요",
                        radius.dim().format(), center.dim().format(),
                    ));
                }
            }
            vec![raw_position(&coordinates[..2]), raw_quantity(&coordinates[2])]
        }
        "표준장면.선분" => vec![raw_position(&coordinates[..2]), raw_position(&coordinates[2..])],
        "표준장면.글" => vec![raw_position(&coordinates), Value::String(content.expect("text"))],
        _ => vec![Value::List(coordinates.chunks_exact(2).map(raw_position).collect())],
    };
    let value = construct_with_meter(name, &args, meter)?;
    let Value::SceneElement(geometry) = &value else {
        return Err("E_SCENE_UNIT: 장면 요소가 필요합니다".into());
    };
    Ok(PlaneElement::Measured { coordinates, geometry: Box::new(geometry.clone()) })
}

pub(crate) fn measured_plane(elements: Vec<PlaneElement>, bounds: Bounds) -> Result<PlaneScene, String> {
    for (axis, pair) in ["가로", "세로"].iter().zip(&bounds) {
        check_axis(&pair[1], &pair[0], axis)?;
        if pair[0].magnitude() >= pair[1].magnitude() {
            return Err("E_SCENE_BOUNDS: 평면 범위는 유한 증가 구간이어야 합니다".into());
        }
    }
    for element in &elements {
        let PlaneElement::Measured { coordinates, .. } = element else {
            return Err("E_SCENE_UNIT: 축에 단위가 있으면 모든 자리에도 단위를 붙이세요".into());
        };
        let [x, y, ..] = coordinates.as_slice() else { return Err("E_SCENE_UNIT: 좌표가 없습니다".into()); };
        check_axis(x, &bounds[0][0], "가로")?;
        check_axis(y, &bounds[1][0], "세로")?;
    }
    let horizontal = pair(&raw_position(&bounds[0]))?;
    let vertical = pair(&raw_position(&bounds[1]))?;
    if horizontal[0] >= horizontal[1] || vertical[0] >= vertical[1] {
        return Err("E_SCENE_BOUNDS: 화면에서 구별할 수 있는 범위를 적으세요".into());
    }
    Ok(PlaneScene { elements, horizontal, vertical, measured_bounds: Some(bounds) })
}

fn scene_elements(elements: &[Value]) -> Result<Vec<PlaneElement>, String> {
    elements.iter().map(|element| match element {
        Value::SceneElement(element) if !matches!(element,PlaneElement::Face3{..}|PlaneElement::Camera3(_)) => Ok(element.clone()),
        _ => Err("E_SCENE_ELEMENT_TYPE: 요소들은 장면요소값 차림이어야 합니다".to_string()),
    }).collect()
}

pub fn construct(name: &str, args: &[Value]) -> Result<Value, String> {
    construct_with_meter(name,args,None)
}
pub fn construct_with_meter(name: &str, args: &[Value],mut meter:Option<&mut crate::work_cost::WorkCostMeter>) -> Result<Value, String> {
    if let Some(result)=space3_source::construct(name,args,meter.as_deref_mut()) {return result;}
    if args.iter().any(measured) {
        let (coordinates, content) = match (name, args) {
            ("표준장면.평면", [Value::List(elements), horizontal, vertical]) =>
                return measured_plane(scene_elements(elements)?, [quantity_pair(horizontal)?, quantity_pair(vertical)?]).map(Value::Scene),
            ("표준장면.원", [center, radius]) => {
                let mut values = quantity_pair(center)?.to_vec();
                values.push(quantity(radius)?);
                (values, None)
            }
            ("표준장면.글", [position, Value::String(text)]) =>
                (quantity_pair(position)?.to_vec(), Some(text.clone())),
            ("표준장면.선분", [a, b]) =>
                (quantity_pair(a)?.into_iter().chain(quantity_pair(b)?).collect(), None),
            ("표준장면.다각형", [Value::List(vertices)]) =>
                (vertices.iter().map(quantity_pair).collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect(), None),
            _ => return Err("E_SCENE_UNIT: 평면의 위치와 범위에 단위를 붙이세요".into()),
        };
        return measured_element(name, coordinates, content, meter).map(Value::SceneElement);
    }
    match (name,args) {
        ("표준장면.선분", [start, end]) => {
            Ok(Value::SceneElement(PlaneElement::Segment { start: pair(start)?, end: pair(end)? }))
        }
        ("표준장면.원", [center, radius]) => {
            let radius = display_radius(radius)?;
            if radius <= Fixed64::ZERO { return Err("E_SCENE_RADIUS: 원 반지름은 양수여야 합니다".into()); }
            Ok(Value::SceneElement(PlaneElement::Circle { center: pair(center)?, radius }))
        }
        ("표준장면.글", [position,Value::String(content)]) =>
            Ok(Value::SceneElement(PlaneElement::Text {position:pair(position)?,content:content.clone()})),
        ("표준장면.다각형", [Value::List(vertices)]) => Ok(Value::SceneElement(polygon(vertices,&mut GeometryMath{meter})?)),
        ("표준장면.평면", [Value::List(elements),horizontal,vertical]) => {
            let horizontal = pair(horizontal)?; let vertical = pair(vertical)?;
            if horizontal[0] >= horizontal[1] || vertical[0] >= vertical[1] {
                return Err("E_SCENE_BOUNDS: 평면 범위는 유한 증가 구간이어야 합니다".into());
            }
            let elements = scene_elements(elements)?;
            if elements.iter().any(|e| matches!(e, PlaneElement::Measured { .. })) {
                return Err("E_SCENE_UNIT: 자리에 단위가 있으면 가로범위와 세로범위에도 단위를 붙이세요".into());
            }
            Ok(Value::Scene(PlaneScene {elements,horizontal,vertical,measured_bounds:None}))
        }
        ("표준보기.장면", [Value::SpaceScene(scene)]) => Ok(Value::View(ViewValue::SpaceScene(scene.clone()))),
        ("표준보기.장면", [Value::Scene(scene)]) => Ok(Value::View(ViewValue::Scene(scene.clone()))),
        ("표준장면.글", [_, _]) => Err("E_SCENE_ARGUMENT: 그림에 글을 넣을 때는 위치 다음에 내용을 글로 적으세요. 수는 `((3) 글로)`처럼 바꾸세요. 예: \"안녕\"".into()),
        _ => Err("E_SCENE_ARGUMENT: 그림을 그릴 때 넣은 값의 개수와 종류를 확인하세요".into()),
    }
}

fn raw_pair(pair: &[Fixed64;2]) -> Json { json!([pair[0].raw_i64().to_string(),pair[1].raw_i64().to_string()]) }
pub fn project_element(element: &PlaneElement) -> Json {
    match element {
        PlaneElement::Measured { geometry, .. } => project_element(geometry),
        PlaneElement::Face3{vertices,source}=>space3_source::project_face(vertices,source.as_ref()),
        PlaneElement::Camera3(camera)=>space3_source::project_camera(camera),
        PlaneElement::Segment { start, end } => json!({"kind":"segment","start":raw_pair(start),"end":raw_pair(end)}),
        PlaneElement::Circle {center,radius} => json!({"kind":"circle","center":raw_pair(center),"radius":radius.raw_i64().to_string()}),
        PlaneElement::Polygon {vertices} => json!({"kind":"polygon","vertices":vertices.iter().map(raw_pair).collect::<Vec<_>>()}),
        PlaneElement::Text {position,content} => json!({"kind":"text","position":raw_pair(position),"content":content}),
        PlaneElement::Image {selection,horizontal,vertical} => {
            let asset=selection.material();
            json!({"kind":"image","horizontal":raw_pair(horizontal),"vertical":raw_pair(vertical),
                "asset":{"owner":hex::encode(asset.owner()),"identity":hex::encode(asset.asset()),
                    "version":asset.version(),"resource_handle":selection.handle().to_hex(),
                    "byte_sha256":hex::encode(asset.byte_sha256()),"byte_size":asset.byte_size(),"mime":asset.mime()},
                "source_content_sha256":hex::encode(selection.source_content_sha256())})
        },
    }
}
pub(crate) fn xy_projection_placeholder() -> Json {
    project_view(&ViewValue::Scene(PlaneScene {measured_bounds:None,elements:Vec::new(),
        horizontal:[Fixed64::ZERO,Fixed64::ONE],vertical:[Fixed64::ZERO,Fixed64::ONE]}))
}

pub fn project_view(view: &ViewValue) -> Json {
    match view {
        ViewValue::Timed {view,..} => project_view(view),
        ViewValue::SpaceScene(scene)=>space3_source::project_scene(scene),
        ViewValue::ResultTable | ViewValue::SelectedResultTable(_) => json!({"kind":"result_table"}),
        ViewValue::SelectedXy(_) | ViewValue::SelectedBar(_)=>xy_projection_placeholder(),
        ViewValue::Scene(scene) => {
            let mut view = json!({"kind":"scene","spatial_profile":"plane2",
                "coordinate_encoding":"fixed64_raw_decimal.v1", "horizontal":raw_pair(&scene.horizontal),
                "vertical":raw_pair(&scene.vertical), "elements":scene.elements.iter().map(project_element).collect::<Vec<_>>()});
            if let Some(bounds) = &scene.measured_bounds {
                view["axis_units"] = json!([bounds[0][0].dim().format(), bounds[1][0].dim().format()]);
            }
            view
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair_value(a:i64,b:i64)->Value {Value::List(vec![Value::Fixed64(Fixed64::from_i64(a)),Value::Fixed64(Fixed64::from_i64(b))])}
    #[test]
    fn circle_radius_and_authored_bounds_fail_closed() {
        assert!(construct("표준장면.원",&[pair_value(0,0),Value::Fixed64(Fixed64::ZERO)]).unwrap_err().contains("E_SCENE_RADIUS"));
        assert!(construct("표준장면.평면",&[Value::List(vec![]),pair_value(1,1),pair_value(0,2)]).unwrap_err().contains("E_SCENE_BOUNDS"));
        assert!(construct("표준보기.장면",&[Value::Pack(Default::default())]).is_err());
    }
    #[test]
    fn values_below_the_renderer_step_are_drawn_and_zero_radius_is_refused() {
        let value=|x:f64|Value::Binary64(ddonirang_core::binary64::Binary64Value::from_bits(x.to_bits(),ddonirang_core::UnitDim::NONE).unwrap());
        for tiny in [1e-12,-1e-12,1e-300] {
            assert_eq!(pair(&Value::List(vec![value(tiny),value(1.0)])).unwrap(),[Fixed64::ZERO,Fixed64::from_i64(1)]);
        }
        let Value::SceneElement(PlaneElement::Circle{radius,..})=construct("표준장면.원",&[pair_value(0,0),value(1e-12)]).unwrap() else {panic!("circle")};
        assert_eq!(radius.raw_i64(),1);
        for radius in [0.0,-1e-12,-1.0] {
            assert!(construct("표준장면.원",&[pair_value(0,0),value(radius)]).unwrap_err().contains("E_SCENE_RADIUS"));
        }
        assert!(pair(&Value::List(vec![value(1e300),value(0.0)])).unwrap_err().contains("E_SCENE_COORDINATE_RANGE"));
    }
    #[test]
    fn polygon_preserves_order_and_rejects_crossing_degeneracy_and_foldback() {
        let vertices=|points:&[(i64,i64)]| Value::List(points.iter().map(|(x,y)|pair_value(*x,*y)).collect());
        for points in [vec![(0,0),(2,0),(2,2),(0,2)],vec![(0,2),(2,2),(2,0),(0,0)],vec![(0,0),(1,0),(2,0),(2,2),(0,2)]] {
            let value=construct("표준장면.다각형",&[vertices(&points)]).unwrap();
            let Value::SceneElement(PlaneElement::Polygon{vertices})=&value else {panic!("typed polygon expected")};
            assert_eq!(vertices.len(),points.len());
            assert_eq!(vertices[0],[Fixed64::from_i64(points[0].0),Fixed64::from_i64(points[0].1)]);
        }
        for points in [vec![(0,0),(2,2),(0,2),(2,0)],vec![(0,0),(1,0),(2,0)],vec![(0,0),(2,0),(1,0),(2,2)],vec![(0,0),(2,0),(2,2),(0,0)]] {
            assert!(construct("표준장면.다각형",&[vertices(&points)]).unwrap_err().contains("E_SCENE_GEOMETRY"));
        }
        let raw=|x,y|Value::List(vec![Value::Fixed64(Fixed64::from_raw_i64(x)),Value::Fixed64(Fixed64::from_raw_i64(y))]);
        assert!(construct("표준장면.다각형",&[Value::List(vec![raw(i64::MIN,i64::MIN),raw(i64::MAX,i64::MIN),raw(i64::MAX,i64::MAX),raw(i64::MIN,i64::MAX)])]).is_ok());
    }
}
