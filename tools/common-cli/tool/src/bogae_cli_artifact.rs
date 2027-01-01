use crate::bogae_bdl::{canonicalize_color, AssetRefV1, BogaeCmd, BogaeCodec, BogaeDrawListV1};
use ddonirang_core::platform::{NuriWorld, ResourceValue};
use ddonirang_core::Fixed64;
use std::collections::{BTreeMap, BTreeSet};

const WIDTH: &str = "보개_그림판_가로";
const HEIGHT: &str = "보개_그림판_세로";
const BACKGROUND: &str = "보개_바탕색";
const LIST: &str = "보개_그림판_목록";

pub(crate) fn draw_list_from_world(world: &NuriWorld, codec: BogaeCodec) -> Result<BogaeDrawListV1, String> {
    let has_alternate_source = |name: &str| {
        matches!(name,
            "보개_태그_목록" | "보개_매핑_목록" | "space2d.shape" |
            "보개_바탕_가로" | "보개_바탕_세로" | "bogae_canvas_w" | "bogae_canvas_h" | "bogae_bg")
            || name.ends_with(".생김새.특성")
            || name.ends_with(".생김새.결")
            || name.ends_with(".모양.트레잇")
    };
    let numbers = world.resource_fixed64_entries();
    let resources = world.resource_value_entries();
    if numbers.iter().any(|(name, _)| has_alternate_source(name))
        || resources.iter().any(|(name, _)| has_alternate_source(name))
    {
        return Err("그림판 목록 외 보개 공급이 함께 있습니다".into());
    }
    let dimension = |name: &str| -> Result<u32, String> {
        let value = world.get_resource_fixed64(name)
            .ok_or_else(|| format!("{name} 크기 자원이 없습니다"))?;
        let px = exact_pixel(value, name)?;
        u32::try_from(px).ok().filter(|px| *px > 0)
            .ok_or_else(|| format!("{name} 크기는 양의 정수여야 합니다"))
    };
    let (width_px, height_px) = (dimension(WIDTH)?, dimension(HEIGHT)?);
    let resource = |name: &str| resources.iter().find(|(key, _)| key == name).map(|(_, value)| value);
    let Some(ResourceValue::String(background)) = resource(BACKGROUND) else {
        return Err("바탕색은 명시된 글이어야 합니다".into());
    };
    let background = canonicalize_color(background, None).map_err(|error| error.message())?;
    let Some(ResourceValue::List(items)) = resource(LIST) else {
        return Err("공급된 그림판 목록이 없습니다".into());
    };
    let mut pixel_items = BTreeMap::new();
    let mut shapes = Vec::new();
    let mut shape_ids = BTreeSet::new();
    for (index, item) in items.iter().enumerate() {
        let fields = draw_fields(item).map_err(|error| format!("{LIST}[{index}] {error}"))?;
        if fields.contains_key("kind") {
            let (id, commands) = typed_shape(&fields, codec)
                .map_err(|error| format!("{LIST}[{index}] {error}"))?;
            if !shape_ids.insert(id) {
                return Err(format!("{LIST}[{index}] 중복 도형 이름 {id}"));
            }
            shapes.extend(commands);
        } else {
            let (command, role) = match fields.get("결") {
                Some(ResourceValue::String(kind)) if kind == "#보개/2D.Text" => (pixel_text(&fields), "글"),
                Some(ResourceValue::String(kind)) if kind == "#보개/2D.Sprite" => (pixel_sprite(&fields), "스프라이트"),
                _ => (rectangle(&fields), "사각형"),
            };
            let (id, command) = command.map_err(|error| format!("{LIST}[{index}] {error}"))?;
            if pixel_items.insert(id, command).is_some() {
                return Err(format!("{LIST}[{index}] 중복 {role} 이름 {id}"));
            }
        }
    }
    if !pixel_items.is_empty() && !shapes.is_empty() {
        return Err("사각형 자원과 실행 도형 목록을 함께 포장할 수 없습니다".into());
    }
    let mut cmds = vec![BogaeCmd::Clear { color: background, aa: false }];
    cmds.extend(pixel_items.into_values());
    cmds.extend(shapes);
    Ok(BogaeDrawListV1 { width_px, height_px, cmds })
}

fn draw_fields(item: &ResourceValue) -> Result<BTreeMap<&str, &ResourceValue>, String> {
    if let ResourceValue::Record { fields, .. } = item {
        if item.is_untyped_pack() { return Ok(fields.iter().map(|(name, value)| (name.as_str(), value)).collect()); }
    }
    let ResourceValue::Map(entries) = item else {
        return Err("사각형 각 항목은 짝맞춤이어야 합니다".into());
    };
    entries.values().map(|entry| match &entry.key {
        ResourceValue::String(key) => Ok((key.as_str(), &entry.value)),
        _ => Err("사각형 열쇠는 글이어야 합니다".to_owned()),
    }).collect()
}

fn rectangle<'a>(fields: &BTreeMap<&str, &'a ResourceValue>) -> Result<(&'a str, BogaeCmd), String> {
    if fields.len() != 7 || !["id", "결", "x", "y", "w", "h", "채움색"].iter().all(|field| fields.contains_key(field)) {
        return Err("사각형 공급 열쇠가 다릅니다".into());
    }
    let text = |name: &str| match fields[name] {
        ResourceValue::String(value) => Ok(value.as_str()),
        _ => Err(format!("{name}{particle} 글이어야 합니다", particle = ddonirang_lang::name_particle(&name, "은"))),
    };
    if text("결")? != "#보개/2D.Rect" {
        return Err("채운 사각형 목록만 지원합니다".into());
    }
    let coordinate = |name: &str| match fields[name] {
        ResourceValue::Fixed64(value) => exact_pixel(*value, name),
        _ => Err(format!("{name}{particle} 수여야 합니다", particle = ddonirang_lang::name_particle(&name, "은"))),
    };
    let (x,y,w,h) = (coordinate("x")?,coordinate("y")?,coordinate("w")?,coordinate("h")?);
    let id = text("id")?;
    if id.is_empty() || w <= 0 || h <= 0 {
        return Err("사각형 이름과 양의 크기가 필요합니다".into());
    }
    let color = canonicalize_color(text("채움색")?, None).map_err(|error| error.message())?;
    Ok((id, BogaeCmd::RectFill { x:x as f32,y:y as f32,w:w as f32,h:h as f32,color,aa:false }))
}

fn pixel_sprite<'a>(fields: &BTreeMap<&str, &'a ResourceValue>) -> Result<(&'a str, BogaeCmd), String> {
    let required = ["id", "결", "x", "y", "w", "h", "uri", "색"];
    if fields.len() != required.len() || !required.iter().all(|key| fields.contains_key(key)) {
        return Err("픽셀 스프라이트 항목의 공급 열쇠가 다릅니다".into());
    }
    let text = |name: &str| match fields[name] {
        ResourceValue::String(value) => Ok(value.as_str()),
        _ => Err(format!("{name}{particle} 글이어야 합니다", particle = ddonirang_lang::name_particle(&name, "은"))),
    };
    let coordinate = |name: &str| match fields[name] {
        ResourceValue::Fixed64(value) => exact_pixel(*value, name),
        _ => Err(format!("{name}{particle} 수여야 합니다", particle = ddonirang_lang::name_particle(&name, "은"))),
    };
    let (x, y, w, h) = (coordinate("x")?, coordinate("y")?, coordinate("w")?, coordinate("h")?);
    let id = text("id")?;
    if id.is_empty() || w <= 0 || h <= 0 {
        return Err("스프라이트 이름과 양의 픽셀 크기가 필요합니다".into());
    }
    let uri = text("uri")?;
    if uri.strip_prefix("sym:").is_none_or(|symbol| symbol.is_empty()) {
        return Err("스프라이트에는 sym: 그림 이름이 필요합니다".into());
    }
    let tint = canonicalize_color(text("색")?, None).map_err(|error| error.message())?;
    let asset = AssetRefV1 { uri: uri.to_owned(), hash_kind: 0, hash32: None };
    Ok((id, BogaeCmd::Sprite { x: x as f32, y: y as f32, w: w as f32, h: h as f32, tint, asset, aa: false }))
}

fn pixel_text<'a>(fields: &BTreeMap<&str, &'a ResourceValue>) -> Result<(&'a str, BogaeCmd), String> {
    let required = ["id", "결", "x", "y", "size", "text", "색"];
    if fields.len() != required.len() || !required.iter().all(|key| fields.contains_key(key)) {
        return Err("픽셀 글 항목의 공급 열쇠가 다릅니다".into());
    }
    let text = |name: &str| match fields[name] {
        ResourceValue::String(value) => Ok(value.as_str()),
        _ => Err(format!("{name}{particle} 글이어야 합니다", particle = ddonirang_lang::name_particle(&name, "은"))),
    };
    let coordinate = |name: &str| match fields[name] {
        ResourceValue::Fixed64(value) => exact_pixel(*value, name),
        _ => Err(format!("{name}{particle} 수여야 합니다", particle = ddonirang_lang::name_particle(&name, "은"))),
    };
    let id = text("id")?;
    let size = coordinate("size")?;
    if id.is_empty() || size <= 0 {
        return Err("글 이름과 양의 픽셀 크기가 필요합니다".into());
    }
    let color = canonicalize_color(text("색")?, None).map_err(|error| error.message())?;
    Ok((id, BogaeCmd::Text {
        x: coordinate("x")? as f32,
        y: coordinate("y")? as f32,
        size_px: size as f32,
        color,
        text: text("text")?.to_owned(),
        aa: false,
    }))
}

fn typed_shape<'a>(
    fields: &BTreeMap<&str, &'a ResourceValue>,
    codec: BogaeCodec,
) -> Result<(&'a str, Vec<BogaeCmd>), String> {
    let text = |name: &str| match fields.get(name) {
        Some(ResourceValue::String(value)) => Ok(value.as_str()),
        _ => Err(format!("{name}{particle} 글이어야 합니다", particle = ddonirang_lang::name_particle(&name, "은"))),
    };
    let coordinate = |name: &str| match fields.get(name) {
        Some(ResourceValue::Fixed64(value)) => exact_shape_coordinate(*value, name, codec),
        _ => Err(format!("{name}{particle} 수여야 합니다", particle = ddonirang_lang::name_particle(&name, "은"))),
    };
    let positive = |name: &str| {
        let value = coordinate(name)?;
        if value <= 0.0 {
            return Err(format!("{name}{particle} 양수여야 합니다", particle = ddonirang_lang::name_particle(&name, "은")));
        }
        Ok(value)
    };
    let color = |name| canonicalize_color(text(name)?, None).map_err(|error| error.message());
    let id = text("id")?;
    if id.is_empty() {
        return Err("빈 도형 이름을 사용할 수 없습니다".into());
    }
    let kind = text("kind")?;
    if codec == BogaeCodec::Bdl1 && matches!(kind, "circle" | "point") {
        return Err("원과 점은 BDL2로 출력해야 합니다".into());
    }
    let commands = match kind {
        "line" if fields.len() == 8 => vec![BogaeCmd::Line {
            x1: coordinate("x1")?, y1: coordinate("y1")?, x2: coordinate("x2")?,
            y2: coordinate("y2")?, thickness: positive("width")?, color: color("stroke")?,
            aa: false,
        }],
        "circle" if fields.len() == 8 => {
            let (cx, cy, r) = (coordinate("x")?, coordinate("y")?, positive("r")?);
            vec![
                BogaeCmd::CircleFill { cx, cy, r, color: color("fill")?, aa: false },
                BogaeCmd::CircleStroke {
                    cx, cy, r, thickness: positive("width")?, color: color("stroke")?, aa: false,
                },
            ]
        }
        "point" if fields.len() == 6 => vec![BogaeCmd::CircleFill {
            cx: coordinate("x")?, cy: coordinate("y")?, r: positive("size")?,
            color: color("color")?, aa: false,
        }],
        _ => return Err("선·원·점의 실행 도형 공급과 일치하지 않습니다".into()),
    };
    Ok((id, commands))
}

fn exact_shape_coordinate(value: Fixed64, field: &str, codec: BogaeCodec) -> Result<f32, String> {
    let raw = value.raw_i64();
    let scale = Fixed64::ONE_RAW as f64;
    let coordinate = (raw as f64 / scale) as f32;
    let exact_f32 = (f64::from(coordinate) * scale) as i128 == i128::from(raw);
    let exact_q24_8 = raw % (1 << 24) == 0 && i32::try_from(raw >> 24).is_ok();
    let exact_codec = match codec {
        BogaeCodec::Bdl1 => raw % Fixed64::ONE_RAW == 0,
        BogaeCodec::Bdl2 => exact_q24_8,
    };
    if !exact_f32 || !exact_codec {
        return Err(format!("{field}{particle} {}에 정확히 표현할 수 없습니다", codec.tag(),
            particle = ddonirang_lang::name_particle(&field, "는")));
    }
    Ok(coordinate)
}

fn exact_pixel(value: Fixed64, name: &str) -> Result<i32, String> {
    if value.raw_i64() % Fixed64::ONE_RAW != 0 {
        return Err(format!("{name}{particle} 정수 픽셀이어야 합니다", particle = ddonirang_lang::name_particle(&name, "은")));
    }
    let px = (value.raw_i64() / Fixed64::ONE_RAW) as i32;
    if (px as f32) as i64 != i64::from(px) {
        return Err(format!("{name} 픽셀은 BDL1에서 정확히 표현할 수 없습니다"));
    }
    Ok(px)
}

