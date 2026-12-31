//! Existing web draw-list JSON projection for committed CLI playback.
use serde_json::json;

use crate::bogae_bdl::{BogaeCmd, BogaeDrawListV1, Rgba};

pub(crate) fn build_drawlist_json(drawlist: &BogaeDrawListV1) -> Result<String, String> {
    let cmds = drawlist.cmds.iter().map(cmd_to_json).collect::<Vec<_>>();
    let payload = json!({
        "version": 1,
        "width_px": drawlist.width_px,
        "height_px": drawlist.height_px,
        "cmds": cmds,
    });
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

fn cmd_to_json(cmd: &BogaeCmd) -> serde_json::Value {
    match cmd {
        BogaeCmd::Clear { color, aa } => json!({
            "kind": "Clear",
            "color": rgba_to_json(*color),
            "aa": aa,
        }),
        BogaeCmd::RectFill {
            x,
            y,
            w,
            h,
            color,
            aa,
        } => json!({
            "kind": "RectFill",
            "x": x,
            "y": y,
            "w": w,
            "h": h,
            "color": rgba_to_json(*color),
            "aa": aa,
        }),
        BogaeCmd::RectStroke {
            x,
            y,
            w,
            h,
            thickness,
            color,
            aa,
        } => json!({
            "kind": "RectStroke",
            "x": x,
            "y": y,
            "w": w,
            "h": h,
            "thickness": thickness,
            "color": rgba_to_json(*color),
            "aa": aa,
        }),
        BogaeCmd::Line {
            x1,
            y1,
            x2,
            y2,
            thickness,
            color,
            aa,
        } => json!({
            "kind": "Line",
            "x1": x1,
            "y1": y1,
            "x2": x2,
            "y2": y2,
            "thickness": thickness,
            "color": rgba_to_json(*color),
            "aa": aa,
        }),
        BogaeCmd::Text {
            x,
            y,
            size_px,
            color,
            text,
            aa,
        } => json!({
            "kind": "Text",
            "x": x,
            "y": y,
            "size_px": size_px,
            "color": rgba_to_json(*color),
            "text": text,
            "aa": aa,
        }),
        BogaeCmd::Sprite {
            x,
            y,
            w,
            h,
            tint,
            asset,
            aa,
        } => json!({
            "kind": "Sprite",
            "x": x,
            "y": y,
            "w": w,
            "h": h,
            "tint": rgba_to_json(*tint),
            "uri": asset.uri,
            "aa": aa,
        }),
        BogaeCmd::CircleFill {
            cx,
            cy,
            r,
            color,
            aa,
        } => json!({
            "kind": "CircleFill",
            "cx": cx,
            "cy": cy,
            "r": r,
            "color": rgba_to_json(*color),
            "aa": aa,
        }),
        BogaeCmd::CircleStroke {
            cx,
            cy,
            r,
            thickness,
            color,
            aa,
        } => json!({
            "kind": "CircleStroke",
            "cx": cx,
            "cy": cy,
            "r": r,
            "thickness": thickness,
            "color": rgba_to_json(*color),
            "aa": aa,
        }),
        BogaeCmd::ArcStroke {
            cx,
            cy,
            r,
            start_turn,
            sweep_turn,
            thickness,
            color,
            aa,
        } => json!({
            "kind": "ArcStroke",
            "cx": cx,
            "cy": cy,
            "r": r,
            "start_turn": start_turn,
            "sweep_turn": sweep_turn,
            "thickness": thickness,
            "color": rgba_to_json(*color),
            "aa": aa,
        }),
        BogaeCmd::CurveCubicStroke {
            p0x,
            p0y,
            p1x,
            p1y,
            p2x,
            p2y,
            p3x,
            p3y,
            thickness,
            color,
            aa,
        } => json!({
            "kind": "CurveCubicStroke",
            "p0x": p0x,
            "p0y": p0y,
            "p1x": p1x,
            "p1y": p1y,
            "p2x": p2x,
            "p2y": p2y,
            "p3x": p3x,
            "p3y": p3y,
            "thickness": thickness,
            "color": rgba_to_json(*color),
            "aa": aa,
        }),
    }
}

fn rgba_to_json(rgba: Rgba) -> serde_json::Value {
    json!({
        "r": rgba.r,
        "g": rgba.g,
        "b": rgba.b,
        "a": rgba.a,
    })
}
