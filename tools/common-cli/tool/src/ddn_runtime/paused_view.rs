//! Exact view values held inside an authenticated execution slice.
use super::evaluation_context::{decode_scope_type, encode_scope_type};
use super::value_bridge::{restore_paused_runtime_value_with_source, save_paused_runtime_value};
use super::{DdnProgram, EvalContext};
use crate::authored_bogae::xy::binary_assets::PreparedBinaryAssets;
use crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1 as Failure;
use ddonirang_core::{Fixed64, ResourceHandle, SourceSpan, UnitDim};
use ddonirang_core::platform::ResourceValue as Saved;
use ddonirang_lang::runtime::{
    BarSelection, BogaeCompositionValue, BogaeRelationValue, BogaeTimePolicy, PlaneElement,
    PlaneScene, ResultTableColumn, ResultTableColumnType, ResultTableSelection, SealedViewRecipe,
    SidePlacement, SpaceCamera, SpaceScene, Value, ViewValue, XySelection,
};
use ddonirang_lang::stdlib::xy_registration_r1::{checked_descriptor, XyMode};

#[derive(Clone, Copy, Default)]
pub(super) struct PausedViewSource<'a> {
    pub(super) program: Option<&'a DdnProgram>,
    pub(super) ordinary: bool,
    pub(super) assets: Option<&'a PreparedBinaryAssets>,
    pub(super) subject: Option<&'a std::cell::RefCell<crate::unit_wire::subject_execution::SubjectExecutionStage>>,
}
impl<'a> PausedViewSource<'a> {
    pub(super) fn context(context: &'a EvalContext<'_>) -> Self {
        Self { program: Some(context.program), ordinary: context.live_slice.is_some_and(|slice| slice.ordinary), assets: context.source_bound_binary_assets, subject: context.subject_stage.as_deref() }
    }

    pub(super) fn restore(self, value: &Saved) -> Result<Value, Failure> {
        restore_paused_runtime_value_with_source(value, self)
    }

    pub(super) fn restore_registered_resource(self, bytes: &[u8]) -> Result<Saved, Failure> {
        crate::unit_wire::display_intent::reopen_paused_registered_value(bytes, |canonical| {
            if let Some(stage) = self.subject {
                return stage.borrow().restore_paused_resource(canonical);
            }
            let program = self.program.ok_or(Failure::UnsupportedDurability)?;
            crate::unit_wire::decode_paused_registered_resource(canonical,
                program.registered_nominal_catalog.as_deref(), &program.registered_atom_contracts)
        })
    }

    // A locator in a suspended image call is admitted against the same
    // source-owned binary registry. Raw ResourceHandle values remain excluded
    // from the generic local-value wire and cannot supply a capability.
    fn restore_asset_handle(self, value: &Saved) -> Result<ResourceHandle, Failure> {
        let program = self.program.ok_or(Failure::UnsupportedDurability)?;
        let assets = self.assets.ok_or(Failure::UnsupportedDurability)?;
        let capture = program.sealed_source_capture().ok_or(Failure::CustodyConflict)?;
        if !assets.matches_source(assets.source_path(), capture) {
            return Err(Failure::CustodyConflict);
        }
        let handle = ResourceHandle::from_raw(number(value)?);
        assets.registry().read_verified_asset_bytes(handle, assets.registry().manifest_sha256())
            .map_err(|_| Failure::CustodyConflict)?;
        Ok(handle)
    }

    fn check_observation_source(self, source: &str) -> Result<(), Failure> {
        if let Some(program) = self.program {
            if program.observation_source_identity() != source { return Err(Failure::CustodyConflict); }
        }
        Ok(())
    }
}

fn text(value: impl Into<String>) -> Saved { Saved::String(value.into()) }
fn row(tag: &str, fields: impl IntoIterator<Item = Saved>) -> Saved {
    Saved::List(std::iter::once(text(tag)).chain(fields).collect())
}
fn list(value: &Saved) -> Result<&[Saved], Failure> {
    match value { Saved::List(values) => Ok(values), _ => Err(Failure::InvalidInput) }
}
fn tag(value: &Saved) -> Result<(&str, &[Saved]), Failure> {
    let [Saved::String(tag), fields @ ..] = list(value)? else { return Err(Failure::InvalidInput); };
    Ok((tag, fields))
}
fn string(value: &Saved) -> Result<&str, Failure> {
    match value { Saved::String(value) => Ok(value), _ => Err(Failure::InvalidInput) }
}
fn number<T: std::str::FromStr + ToString>(value: &Saved) -> Result<T, Failure> {
    let value = string(value)?;
    let parsed: T = value.parse().map_err(|_| Failure::InvalidInput)?;
    if parsed.to_string() != value { return Err(Failure::InvalidInput); }
    Ok(parsed)
}
fn fixed(value: &Saved) -> Result<Fixed64, Failure> {
    match value { Saved::Fixed64(value) => Ok(*value), _ => Err(Failure::InvalidInput) }
}
fn optional<T>(value: &Saved, read: impl FnOnce(&Saved) -> Result<T, Failure>) -> Result<Option<T>, Failure> {
    if matches!(value, Saved::None) { Ok(None) } else { read(value).map(Some) }
}
fn points<const N: usize>(value: &[Fixed64; N]) -> Saved {
    Saved::List(value.iter().copied().map(Saved::Fixed64).collect())
}
fn read_points<const N: usize>(value: &Saved) -> Result<[Fixed64; N], Failure> {
    let values = list(value)?;
    if values.len() != N { return Err(Failure::InvalidInput); }
    let mut result = [Fixed64::ZERO; N];
    for (slot, value) in result.iter_mut().zip(values) { *slot = fixed(value)?; }
    Ok(result)
}
fn location(value: Option<[u32; 4]>) -> Saved {
    value.map_or(Saved::None, |value| Saved::List(value.into_iter().map(|v| text(v.to_string())).collect()))
}
fn read_location(value: &Saved) -> Result<Option<[u32; 4]>, Failure> {
    optional(value, |value| {
        let [a, b, c, d] = list(value)? else { return Err(Failure::InvalidInput); };
        Ok([number(a)?, number(b)?, number(c)?, number(d)?])
    })
}
fn span(value: Option<&SourceSpan>) -> Saved {
    value.map_or(Saved::None, |value| Saved::List(vec![
        text(&value.file), text(value.start_line.to_string()), value.start_col.map_or(Saved::None, |v| text(v.to_string())),
        text(value.end_line.to_string()), value.end_col.map_or(Saved::None, |v| text(v.to_string())),
    ]))
}
fn read_span(value: &Saved) -> Result<Option<SourceSpan>, Failure> {
    optional(value, |value| {
        let [file, start, start_col, end, end_col] = list(value)? else { return Err(Failure::InvalidInput); };
        Ok(SourceSpan { file: string(file)?.to_owned(), start_line: number(start)?, start_col: optional(start_col, number)?,
            end_line: number(end)?, end_col: optional(end_col, number)? })
    })
}

fn save_policy(value: BogaeTimePolicy) -> Saved {
    match value {
        BogaeTimePolicy::Common => row("common", []),
        BogaeTimePolicy::Fixed(value) => row("fixed", [text(value.to_string())]),
        BogaeTimePolicy::Relative(value) => row("relative", [text(value.to_string())]),
    }
}
fn read_policy(value: &Saved) -> Result<BogaeTimePolicy, Failure> {
    match tag(value)? {
        ("common", []) => Ok(BogaeTimePolicy::Common),
        ("fixed", [value]) => Ok(BogaeTimePolicy::Fixed(number(value)?)),
        ("relative", [value]) => Ok(BogaeTimePolicy::Relative(number(value)?)),
        _ => Err(Failure::InvalidInput),
    }
}

fn save_column(column: &ResultTableColumn) -> Result<Saved, Failure> {
    let kind = match &column.kind {
        ResultTableColumnType::Existing(kind) => row("type", [encode_scope_type(kind)?]),
        ResultTableColumnType::Unit(dim) => row("unit", [Saved::List(dim.exponents().into_iter().map(|n| text(n.to_string())).collect())]),
    };
    Ok(Saved::List(vec![text(column.declaration.to_string()), text(column.observation.to_string()),
        text(&column.name), text(&column.source_ref), kind]))
}
fn read_column(value: &Saved) -> Result<ResultTableColumn, Failure> {
    let [declaration, observation, name, source_ref, kind] = list(value)? else { return Err(Failure::InvalidInput); };
    let kind = match tag(kind)? {
        ("type", [kind]) => ResultTableColumnType::Existing(decode_scope_type(kind)?),
        ("unit", [axes]) => {
            let axes: [i8; UnitDim::AXIS_COUNT] = list(axes)?.iter().map(number).collect::<Result<Vec<_>, _>>()?
                .try_into().map_err(|_| Failure::InvalidInput)?;
            ResultTableColumnType::Unit(UnitDim::from_exponents(axes))
        }
        _ => return Err(Failure::InvalidInput),
    };
    Ok(ResultTableColumn { declaration: number(declaration)?, observation: number(observation)?,
        name: string(name)?.to_owned(), source_ref: string(source_ref)?.to_owned(), kind })
}
fn save_columns(columns: &[ResultTableColumn]) -> Result<Saved, Failure> {
    Ok(Saved::List(columns.iter().map(save_column).collect::<Result<_, _>>()?))
}
fn read_columns(value: &Saved) -> Result<Vec<ResultTableColumn>, Failure> {
    list(value)?.iter().map(read_column).collect()
}

fn save_camera(camera: &SpaceCamera) -> Saved {
    Saved::List(vec![points(&camera.position), points(&camera.look_at), points(&camera.up),
        Saved::Fixed64(camera.vertical_fov_degrees), span(camera.source.as_ref())])
}
fn read_camera(value: &Saved) -> Result<SpaceCamera, Failure> {
    let [position, look_at, up, fov, source] = list(value)? else { return Err(Failure::InvalidInput); };
    Ok(SpaceCamera { position: read_points(position)?, look_at: read_points(look_at)?, up: read_points(up)?,
        vertical_fov_degrees: fixed(fov)?, source: read_span(source)? })
}
fn save_element(element: &PlaneElement) -> Saved {
    match element {
        PlaneElement::Measured { coordinates, geometry } => row("measured", [
            Saved::List(coordinates.iter().cloned().map(Saved::ExactUnitV1).collect()),
            save_element(geometry),
        ]),
        PlaneElement::Face3 { vertices, source } => row("face", [Saved::List(vertices.iter().map(points).collect()), span(source.as_ref())]),
        PlaneElement::Camera3(camera) => row("camera", [save_camera(camera)]),
        PlaneElement::Circle { center, radius } => row("circle", [points(center), Saved::Fixed64(*radius)]),
        PlaneElement::Segment { start, end } => row("segment", [points(start), points(end)]),
        PlaneElement::Polygon { vertices } => row("polygon", [Saved::List(vertices.iter().map(points).collect())]),
        PlaneElement::Text { position, content } => row("text", [points(position), text(content)]),
        PlaneElement::Image { selection, horizontal, vertical } => row("png", [
            text(selection.handle().raw().to_string()), text(hex::encode(selection.source_content_sha256())),
            text(hex::encode(selection.material().owner())), text(hex::encode(selection.material().asset())),
            text(selection.material().version().to_string()), text(hex::encode(selection.material().byte_sha256())),
            points(horizontal), points(vertical),
        ]),
    }
}
fn read_element(value: &Saved, source: PausedViewSource<'_>) -> Result<PlaneElement, Failure> {
    Ok(match tag(value)? {
        ("measured", [values, geometry]) => {
            let coefficients = read_quantities(values)?;
            let name = match tag(geometry)?.0 {
                "circle" => "표준장면.원", "segment" => "표준장면.선분",
                "polygon" => "표준장면.다각형", "text" => "표준장면.글",
                _ => return Err(Failure::InvalidInput),
            };
            let expected = read_element(geometry, source)?;
            let content = match &expected { PlaneElement::Text { content, .. } => Some(content.clone()), _ => None };
            let element = crate::scene_value::measured_element(name, coefficients, content, None)
                .map_err(|_| Failure::InvalidInput)?;
            if !matches!(&element, PlaneElement::Measured { geometry, .. } if **geometry == expected) {
                return Err(Failure::CustodyConflict);
            }
            element
        }
        ("face", [vertices, span]) => PlaneElement::Face3 { vertices: list(vertices)?.iter().map(read_points).collect::<Result<_, _>>()?, source: read_span(span)? },
        ("camera", [camera]) => PlaneElement::Camera3(read_camera(camera)?),
        ("circle", [center, radius]) => PlaneElement::Circle { center: read_points(center)?, radius: fixed(radius)? },
        ("segment", [start, end]) => PlaneElement::Segment { start: read_points(start)?, end: read_points(end)? },
        ("polygon", [vertices]) => PlaneElement::Polygon { vertices: list(vertices)?.iter().map(read_points).collect::<Result<_, _>>()? },
        ("text", [position, content]) => PlaneElement::Text { position: read_points(position)?, content: string(content)?.to_owned() },
        ("png", [handle, sha, owner, asset, version, digest, horizontal, vertical]) => {
            let program = source.program.ok_or(Failure::UnsupportedDurability)?;
            let assets = source.assets.ok_or(Failure::UnsupportedDurability)?;
            let capture = program.sealed_source_capture().ok_or(Failure::CustodyConflict)?;
            let horizontal = Value::List(read_points::<2>(horizontal)?.into_iter().map(Value::Fixed64).collect());
            let vertical = Value::List(read_points::<2>(vertical)?.into_iter().map(Value::Fixed64).collect());
            let candidate = crate::authored_bogae::xy::runtime_static_png::construct_candidate(
                assets, capture, ResourceHandle::from_raw(number(handle)?), &horizontal, &vertical,
            ).map_err(|_| Failure::CustodyConflict)?;
            crate::authored_bogae::xy::runtime_static_png::require_independent_physical_review().map_err(|_| Failure::CustodyConflict)?;
            let Value::SceneElement(PlaneElement::Image { selection, horizontal, vertical }) = &candidate else {
                return Err(Failure::CustodyConflict);
            };
            if string(sha)? != hex::encode(selection.source_content_sha256())
                || string(owner)? != hex::encode(selection.material().owner())
                || string(asset)? != hex::encode(selection.material().asset())
                || number::<u64>(version)? != selection.material().version()
                || string(digest)? != hex::encode(selection.material().byte_sha256()) {
                return Err(Failure::CustodyConflict);
            }
            PlaneElement::Image { selection: selection.clone(), horizontal: *horizontal, vertical: *vertical }
        }
        _ => return Err(Failure::InvalidInput),
    })
}
fn save_elements(elements: &[PlaneElement]) -> Saved { Saved::List(elements.iter().map(save_element).collect()) }
fn read_elements(value: &Saved, source: PausedViewSource<'_>) -> Result<Vec<PlaneElement>, Failure> {
    list(value)?.iter().map(|value| read_element(value, source)).collect()
}
fn read_quantities(value: &Saved) -> Result<Vec<ddonirang_core::exact_unit::ExactUnitValue>, Failure> {
    list(value)?.iter().map(|q| match q {
        Saved::ExactUnitV1(value) => Ok(value.clone()),
        _ => Err(Failure::InvalidInput),
    }).collect()
}
fn save_scene(scene: &PlaneScene) -> Saved {
    let mut fields = vec![save_elements(&scene.elements), points(&scene.horizontal), points(&scene.vertical)];
    if let Some(bounds) = &scene.measured_bounds {
        fields.push(Saved::List(bounds.iter().flatten().cloned().map(Saved::ExactUnitV1).collect()));
    }
    Saved::List(fields)
}
fn read_scene(value: &Saved, source: PausedViewSource<'_>) -> Result<PlaneScene, Failure> {
    let [elements, horizontal, vertical, rest @ ..] = list(value)? else { return Err(Failure::InvalidInput); };
    let elements = read_elements(elements, source)?;
    let horizontal = read_points(horizontal)?;
    let vertical = read_points(vertical)?;
    match rest {
        [] if !elements.iter().any(|e| matches!(e, PlaneElement::Measured { .. })) =>
            Ok(PlaneScene { elements, horizontal, vertical, measured_bounds: None }),
        [values] => {
            let [x0, x1, y0, y1]: [ddonirang_core::exact_unit::ExactUnitValue; 4] = read_quantities(values)?.try_into().map_err(|_| Failure::InvalidInput)?;
            let scene = crate::scene_value::measured_plane(elements, [[x0, x1], [y0, y1]])
                .map_err(|_| Failure::InvalidInput)?;
            if scene.horizontal != horizontal || scene.vertical != vertical { return Err(Failure::CustodyConflict); }
            Ok(scene)
        }
        _ => Err(Failure::InvalidInput),
    }
}
fn save_space(scene: &SpaceScene) -> Saved {
    Saved::List(vec![save_elements(&scene.elements), save_camera(&scene.camera), span(scene.source.as_ref())])
}
fn read_space(value: &Saved, source: PausedViewSource<'_>) -> Result<SpaceScene, Failure> {
    let [elements, camera, location] = list(value)? else { return Err(Failure::InvalidInput); };
    Ok(SpaceScene { elements: read_elements(elements, source)?, camera: read_camera(camera)?, source: read_span(location)? })
}

pub(super) fn checked_result_table_descriptor() -> Result<ddonirang_lang::stdlib::CheckedResultTableDescriptor, String> {
    let (raw, digest) = ddonirang_lang::stdlib::result_table_registration_material(1)
        .ok_or("E_AUTHORED_BOGAE: 고정 등록 판본이 없습니다")?;
    let material: serde_json::Value = serde_json::from_str(raw)
        .map_err(|_| "E_AUTHORED_BOGAE: 등록 자료가 손상됐습니다")?;
    let identity = |key: &str| -> Result<[u8; 32], String> {
        let value = material[key].as_str().ok_or("E_AUTHORED_BOGAE: 등록 정체가 없습니다")?;
        hex::decode(value).ok().and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| "E_AUTHORED_BOGAE: 등록 정체 크기가 다릅니다".to_owned())
    };
    ddonirang_lang::stdlib::lookup_result_table_registration(&identity("owner")?, &identity("definition")?, 1, digest, &[])
}

fn save_view(view: &ViewValue) -> Result<Saved, Failure> {
    let mut policies = Vec::new();
    let mut base = view;
    while let ViewValue::Timed { view, policy } = base {
        policies.push(save_policy(*policy));
        base = view;
    }
    let value = match base {
        ViewValue::ResultTable => row("table", []),
        ViewValue::SelectedResultTable(selection) => row("selected-table", [text(selection.source()), save_columns(selection.columns())?]),
        ViewValue::SelectedBar(selection) => row("bar", [text(selection.source()), save_columns(selection.columns())?,
            text(selection.unit()), text(selection.title())]),
        ViewValue::SelectedXy(selection) => {
            let mode = match selection.registered_mode() { None => "timeline", Some(XyMode::Scatter) => "scatter", Some(XyMode::Polyline) => "polyline" };
            let units = selection.display_units().map_or(Saved::None, |units| Saved::List(units.into_iter().map(|unit| text(unit.symbol)).collect()));
            row("xy", [text(mode), text(selection.source()), save_columns(selection.axes())?, units])
        }
        ViewValue::Scene(scene) => row("scene", [save_scene(scene)]),
        ViewValue::SpaceScene(scene) => row("space", [save_space(scene)]),
        ViewValue::Timed { .. } => unreachable!("time wrappers already removed"),
    };
    Ok(Saved::List(vec![Saved::List(policies), value]))
}
fn read_view(value: &Saved, source: PausedViewSource<'_>) -> Result<ViewValue, Failure> {
    let [policies, base] = list(value)? else { return Err(Failure::InvalidInput); };
    let mut view = match tag(base)? {
        ("table", []) => ViewValue::ResultTable,
        ("selected-table", [identity, columns]) => {
            let identity = string(identity)?;
            source.check_observation_source(identity)?;
            let descriptor = checked_result_table_descriptor().map_err(|_| Failure::CustodyConflict)?;
            let selected = ResultTableSelection::from_resolved_source(&descriptor, identity.to_owned(), read_columns(columns)?)
                .map_err(|_| Failure::CustodyConflict)?;
            ViewValue::SelectedResultTable(selected)
        }
        ("bar", [identity, columns, unit, title]) => {
            let identity = string(identity)?;
            source.check_observation_source(identity)?;
            let columns = read_columns(columns)?.try_into().map_err(|_| Failure::InvalidInput)?;
            let selected = BarSelection::from_resolved_source(identity.to_owned(), columns, string(unit)?.to_owned(), string(title)?.to_owned())
                .map_err(|_| Failure::CustodyConflict)?;
            ViewValue::SelectedBar(selected)
        }
        ("xy", [mode, identity, axes, units]) => {
            let identity = string(identity)?;
            source.check_observation_source(identity)?;
            let axes = read_columns(axes)?.try_into().map_err(|_| Failure::InvalidInput)?;
            let mut selected = match string(mode)? {
                "timeline" => XySelection::from_timeline_source(identity.to_owned(), axes),
                "scatter" | "polyline" => {
                    let mode = if string(mode)? == "scatter" { XyMode::Scatter } else { XyMode::Polyline };
                    let descriptor = checked_descriptor(mode).map_err(|_| Failure::CustodyConflict)?;
                    XySelection::from_resolved_source(&descriptor, identity.to_owned(), axes)
                }
                _ => return Err(Failure::InvalidInput),
            }.map_err(|_| Failure::CustodyConflict)?;
            if let Some(units) = optional(units, |units| {
                let [x, y] = list(units)? else { return Err(Failure::InvalidInput); };
                let unit = |value| ddonirang_core::unit_spec_from_symbol(string(value)?).ok_or(Failure::InvalidInput);
                Ok([unit(x)?, unit(y)?])
            })? {
                selected = selected.with_display_units(units).map_err(|_| Failure::CustodyConflict)?;
            }
            ViewValue::SelectedXy(selected)
        }
        ("scene", [scene]) => ViewValue::Scene(read_scene(scene, source)?),
        ("space", [scene]) => ViewValue::SpaceScene(read_space(scene, source)?),
        _ => return Err(Failure::InvalidInput),
    };
    for policy in list(policies)?.iter().rev() {
        view = ViewValue::Timed { view: Box::new(view), policy: read_policy(policy)? };
    }
    Ok(view)
}
fn save_recipe(recipe: &SealedViewRecipe) -> Saved {
    Saved::List(vec![text(&recipe.source_identity), text(&recipe.definition_name),
        text(recipe.definition_span[0].to_string()), text(recipe.definition_span[1].to_string()),
        text(&recipe.parameter_type), text(&recipe.seal), text(recipe.validation_visits.to_string())])
}
fn read_recipe(value: &Saved, source: PausedViewSource<'_>) -> Result<SealedViewRecipe, Failure> {
    let [identity, name, start, end, parameter, seal, visits] = list(value)? else { return Err(Failure::InvalidInput); };
    let recipe = SealedViewRecipe { source_identity: string(identity)?.to_owned(), definition_name: string(name)?.to_owned(),
        definition_span: [number(start)?, number(end)?], parameter_type: string(parameter)?.to_owned(),
        seal: string(seal)?.to_owned(), validation_visits: number(visits)? };
    if let Some(program) = source.program {
        let seed = program.functions.get(&recipe.definition_name).ok_or(Failure::CustodyConflict)?;
        let overloaded = program.ordinary_overloads.iter().filter(|(_, rows)| rows.len() != 1)
            .map(|(name, _)| name.clone()).collect();
        let expected = crate::bogae_recipe::seal(seed, &program.source_identity, &program.functions, &overloaded)
            .map_err(|_| Failure::CustodyConflict)?;
        if expected != recipe { return Err(Failure::CustodyConflict); }
    }
    Ok(recipe)
}
fn save_relation(relation: &BogaeRelationValue) -> Result<Saved, Failure> {
    let view = save_view(relation.view())?;
    let location = location(relation.source_location());
    let time = relation.time_override().map_or(Saved::None, save_policy);
    Ok(match relation {
        BogaeRelationValue::Primary { .. } => row("primary", [view, location, time]),
        BogaeRelationValue::Overlay { basis_location, order, .. } => row("overlay", [view, location, time, self::location(*basis_location), text(order.to_string())]),
        BogaeRelationValue::Side { placement, .. } => row("side", [view, location, time, text(placement.authored_name())]),
        BogaeRelationValue::Magnifier { target, recipe, .. } => {
            crate::bogae_recipe::project_target(target).map_err(|_| Failure::UnsupportedDurability)?;
            row("magnifier", [view, location, time, save_recipe(recipe), save_paused_runtime_value(target)?])
        }
    })
}
// A magnifier target admits only the existing sealed target shapes. Reject
// other tags before decoding a nested relation or arbitrary view structure.
fn check_target_supply(value: &Saved) -> Result<(), Failure> {
    let mut pending = vec![(value, 0usize)];
    let mut visits = 0usize;
    while let Some((value, depth)) = pending.pop() {
        visits += 1;
        if visits > 4096 || depth >= 64 { return Err(Failure::LimitExceeded); }
        match tag(value)? {
            ("list", [items]) => pending.extend(list(items)?.iter().map(|item| (item, depth + 1))),
            ("pack", [fields]) => {
                for field in list(fields)? {
                    let [Saved::String(_), value] = list(field)? else { return Err(Failure::InvalidInput); };
                    pending.push((value, depth + 1));
                }
            }
            ("value", [Saved::None | Saved::Bool(_) | Saved::Fixed64(_) | Saved::String(_)]) => {}
            ("bogae", [element]) if matches!(tag(element)?, ("element", [value]) if matches!(tag(value)?, ("circle", [_, _]))) => {}
            _ => return Err(Failure::CustodyConflict),
        }
    }
    Ok(())
}

fn read_relation(value: &Saved, source: PausedViewSource<'_>) -> Result<BogaeRelationValue, Failure> {
    let (kind, fields) = tag(value)?;
    let [view, location, time, rest @ ..] = fields else { return Err(Failure::InvalidInput); };
    let view = read_view(view, source)?;
    let source_location = read_location(location)?;
    let time_override = optional(time, read_policy)?;
    Ok(match (kind, rest) {
        ("primary", []) => BogaeRelationValue::Primary { view, source_location, time_override },
        ("overlay", [basis, order]) => BogaeRelationValue::Overlay { view, source_location, time_override,
            basis_location: read_location(basis)?, order: number(order)? },
        ("side", [placement]) => BogaeRelationValue::Side { view, source_location, time_override,
            placement: SidePlacement::from_authored(string(placement)?).ok_or(Failure::InvalidInput)? },
        ("magnifier", [recipe, target]) => {
            let recipe = read_recipe(recipe, source)?;
            check_target_supply(target)?;
            let target = restore_paused_runtime_value_with_source(target, source)?;
            crate::bogae_recipe::project_target(&target).map_err(|_| Failure::CustodyConflict)?;
            BogaeRelationValue::Magnifier { target: Box::new(target), recipe, view, source_location, time_override }
        }
        _ => return Err(Failure::InvalidInput),
    })
}

pub(super) fn save(value: &Value) -> Result<Option<Saved>, Failure> {
    let saved = match value {
        Value::ResourceHandle(value) => row("asset-handle", [text(value.raw().to_string())]),
        Value::TimePolicy(value) => row("time", [save_policy(*value)]),
        Value::SceneElement(value) => row("element", [save_element(value)]),
        Value::Scene(value) => row("plane", [save_scene(value)]),
        Value::SpaceScene(value) => row("space", [save_space(value)]),
        Value::View(value) => row("view", [save_view(value)?]),
        Value::BogaeRelation(value) => row("relation", [save_relation(value)?]),
        Value::BogaeComposition(value) => row("composition", [Saved::List(value.relations().iter().map(save_relation).collect::<Result<_, _>>()?)]),
        _ => return Ok(None),
    };
    Ok(Some(saved))
}

pub(super) fn restore(value: &Saved, source: PausedViewSource<'_>) -> Result<Value, Failure> {
    Ok(match tag(value)? {
        ("asset-handle", [value]) => Value::ResourceHandle(source.restore_asset_handle(value)?),
        ("time", [value]) => Value::TimePolicy(read_policy(value)?),
        ("element", [value]) => Value::SceneElement(read_element(value, source)?),
        ("plane", [value]) => Value::Scene(read_scene(value, source)?),
        ("space", [value]) => Value::SpaceScene(read_space(value, source)?),
        ("view", [value]) => Value::View(read_view(value, source)?),
        ("relation", [value]) => Value::BogaeRelation(read_relation(value, source)?),
        ("composition", [values]) => Value::BogaeComposition(BogaeCompositionValue::from_relations(
            list(values)?.iter().map(|value| read_relation(value, source)).collect::<Result<_, _>>()?,
        ).map_err(|_| Failure::CustodyConflict)?),
        _ => return Err(Failure::InvalidInput),
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_scene_and_geometry_roundtrip_keep_exact_source_spans() {
        let f = Fixed64::from_i64;
        let span = SourceSpan { file: "작품/공간.ddn".into(), start_line: 2, start_col: Some(3), end_line: 4, end_col: Some(5) };
        let camera = SpaceCamera { position: [f(0), f(0), f(5)], look_at: [f(0); 3], up: [f(0),f(1),f(0)],
            vertical_fov_degrees: f(45), source: Some(span.clone()) };
        let face = PlaneElement::Face3 { vertices: vec![[f(0); 3], [f(1),f(0),f(0)], [f(0),f(1),f(0)]], source: Some(span.clone()) };
        let scene = SpaceScene { elements: vec![face.clone()], camera: camera.clone(), source: Some(span) };
        for value in [
            Value::SceneElement(face), Value::SceneElement(PlaneElement::Camera3(camera)),
            Value::SpaceScene(scene.clone()),
            Value::View(ViewValue::Timed { view: Box::new(ViewValue::SpaceScene(scene)), policy: BogaeTimePolicy::Relative(-2) }),
        ] {
            let saved = save_paused_runtime_value(&value).unwrap();
            assert_eq!(PausedViewSource::default().restore(&saved).unwrap(), value);
        }
    }

    #[test]
    fn png_resume_rebinds_actual_source_bytes_and_registration() {
        use std::collections::HashMap;
        let code = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } 아니면 { 합 <- 0. }. }. \
            그림 := (그림쓸감=@\"images/pixel.png\", 가로범위=차림[-2,2], 세로범위=차림[0,1]) 표준장면.그림. \
            장면 := (요소들=차림[그림], 가로범위=차림[-2,2], 세로범위=차림[0,1]) 표준장면.평면. \
            보기 := (장면=장면) 표준보기.장면. ((남은=4) 합) 보여주기.";
        let program = DdnProgram::from_v25_source_with_mode(code, "main.ddn", ddonirang_lang::ParseMode::Strict).unwrap();
        let capture = program.sealed_source_capture().unwrap();
        let path = "images/pixel.png";
        let bytes = include_bytes!("../../tests/bogae_xy/fixtures/배치방향_2x2.png").to_vec();
        let handle = ddonirang_core::asset_handle_from_bundle_path("binary-input-ui-fixture", path);
        let manifest = serde_json::json!({"version":"v0","bundle_id":"binary-input-ui-fixture","hash_algo":"blake3","entries":[{
            "path":path,"handle":handle.to_hex(),"hash":blake3::hash(&bytes).to_hex().to_string(),"size":bytes.len(),"mime":"image/png"}]});
        let project = serde_json::json!({"schema":crate::local_project::VIRTUAL_PROJECT_SOURCE_SCHEMA,"root_path":"main.ddn","entry_path":"main.ddn","files":[
            {"path":"main.ddn","role":"ddn_source","utf8_text":code},
            {"path":"ddn.asset.json","role":"asset_manifest","utf8_text":manifest.to_string()}]});
        let files = HashMap::from([(path.into(), bytes)]);
        let assets = crate::authored_bogae::xy::binary_assets::prepare_binary_assets(&project.to_string(), &files, "main.ddn", capture).unwrap();
        let bounds = |a, b| Value::List(vec![Value::Fixed64(Fixed64::from_i64(a)), Value::Fixed64(Fixed64::from_i64(b))]);
        let value = crate::authored_bogae::xy::runtime_static_png::construct_candidate(&assets, capture, handle, &bounds(-2,2), &bounds(0,1)).unwrap();
        let saved = save_paused_runtime_value(&value).unwrap();
        let source = PausedViewSource { program: Some(&program), ordinary: false, assets: Some(&assets), subject: None };
        assert_eq!(source.restore(&saved).unwrap(), value);
        let locator = Value::ResourceHandle(handle);
        let locator_saved = save_paused_runtime_value(&locator).unwrap();
        assert_eq!(source.restore(&locator_saved).unwrap(), locator);
        assert_eq!(PausedViewSource::default().restore(&locator_saved), Err(Failure::UnsupportedDurability));
        let unknown = save_paused_runtime_value(&Value::ResourceHandle(ResourceHandle::from_raw(0))).unwrap();
        assert_eq!(source.restore(&unknown), Err(Failure::CustodyConflict));
        assert_eq!(PausedViewSource::default().restore(&saved), Err(Failure::UnsupportedDurability));
        let different = DdnProgram::from_v25_source("2 보여주기.\n", "main.ddn").unwrap();
        assert_eq!(PausedViewSource { program: Some(&different), ordinary: false, assets: Some(&assets), subject: None }.restore(&saved), Err(Failure::CustodyConflict));
        let assets = std::sync::Arc::new(assets);
        let limits = crate::work_cost::StandardResourceLimitsV1 { slice_work_cost: 5, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE };
        let mut baseline = super::super::DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let mut resumed = super::super::DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        baseline.set_source_bound_binary_assets(assets.clone()).unwrap();
        resumed.set_source_bound_binary_assets(assets).unwrap();
        let world = ddonirang_core::platform::NuriWorld::new();
        let parent = world.state_hash();
        let input = ddonirang_core::InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let defaults = HashMap::new();
        let parameters = std::collections::BTreeMap::new();
        let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
        let mut accepted = None;
        let mut pauses = 0;
        for _ in 0..500 {
            match resumed.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                Some(candidate) => { accepted = Some(candidate); break; }
                None => pauses += 1,
            }
            assert_eq!(world.state_hash(), parent);
            assert_eq!(resumed.work_cost_receipt().counters, Default::default());
        }
        assert!(pauses > 0);
        let resumed = resumed.commit_prepared_update(accepted.expect("image computation completes"), None).unwrap();
        assert_eq!(resumed.bogae_projection, baseline.bogae_projection);
        assert_eq!(resumed.display_outputs, baseline.display_outputs);
        assert_eq!(resumed.work_cost, baseline.work_cost);

    }
}
