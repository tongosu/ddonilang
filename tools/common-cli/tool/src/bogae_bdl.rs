//! The existing BDL1/BDL2 draw-list codec shared by the maintenance CLIs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value as JsonValue;

use crate::runtime_compatibility_number::Fixed64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "internal-tools", derive(clap::ValueEnum))]
pub enum BogaeCodec {
    Bdl1,
    Bdl2,
}

impl BogaeCodec {
    pub fn tag(self) -> &'static str {
        match self {
            BogaeCodec::Bdl1 => "BDL1",
            BogaeCodec::Bdl2 => "BDL2",
        }
    }

    pub fn file_ext(self) -> &'static str {
        match self {
            BogaeCodec::Bdl1 => "bdl1",
            BogaeCodec::Bdl2 => "bdl2",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmdPolicyMode {
    None,
    Cap,
    Summary,
}

#[derive(Clone, Copy, Debug)]
pub struct CmdPolicyConfig {
    pub mode: CmdPolicyMode,
    pub cap: u32,
}

impl CmdPolicyConfig {
    pub fn none() -> Self {
        Self {
            mode: CmdPolicyMode::None,
            cap: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CmdPolicyEvent {
    pub mode: CmdPolicyMode,
    pub cap: u32,
    pub cmd_count: u32,
}

#[derive(Clone, Debug)]
pub struct BogaeOutput {
    pub drawlist: BogaeDrawListV1,
    pub detbin: Vec<u8>,
    pub hash: String,
    pub codec: BogaeCodec,
}

#[doc(hidden)]
pub fn encode_cli_output(
    drawlist: BogaeDrawListV1,
    policy: CmdPolicyConfig,
    codec: BogaeCodec,
) -> Result<(BogaeOutput, Option<CmdPolicyEvent>), BogaeError> {
    let (drawlist, event) = apply_cmd_policy(drawlist, policy)?;
    let detbin = match codec {
        BogaeCodec::Bdl1 => encode_drawlist_detbin(&drawlist),
        BogaeCodec::Bdl2 => encode_drawlist_detbin_bdl2(&drawlist),
    };
    let hash = hash_drawlist_detbin(&detbin);
    Ok((
        BogaeOutput {
            drawlist,
            detbin,
            hash,
            codec,
        },
        event,
    ))
}

fn apply_cmd_policy(
    mut drawlist: BogaeDrawListV1,
    policy: CmdPolicyConfig,
) -> Result<(BogaeDrawListV1, Option<CmdPolicyEvent>), BogaeError> {
    if matches!(policy.mode, CmdPolicyMode::None) {
        return Ok((drawlist, None));
    }
    let cmd_count = drawlist.cmds.len() as u32;
    if cmd_count <= policy.cap {
        return Ok((drawlist, None));
    }
    match policy.mode {
        CmdPolicyMode::None => Ok((drawlist, None)),
        CmdPolicyMode::Cap => Err(BogaeError::CmdCap {
            cap: policy.cap,
            cmd_count,
        }),
        CmdPolicyMode::Summary => {
            let keep = if policy.cap <= 1 {
                policy.cap as usize
            } else {
                (policy.cap - 1) as usize
            };
            let mut cmds = Vec::with_capacity(policy.cap as usize);
            cmds.extend(drawlist.cmds.iter().take(keep).cloned());
            if policy.cap > 1 {
                cmds.push(BogaeCmd::Text {
                    x: 0.0,
                    y: 0.0,
                    size_px: 12.0,
                    color: Rgba {
                        r: 255,
                        g: 64,
                        b: 64,
                        a: 255,
                    },
                    text: format!("cmds {} > cap {}", cmd_count, policy.cap),
                    aa: false,
                });
            }
            drawlist.cmds = cmds;
            Ok((
                drawlist,
                Some(CmdPolicyEvent {
                    mode: policy.mode,
                    cap: policy.cap,
                    cmd_count,
                }),
            ))
        }
    }
}

#[derive(Clone, Debug)]
pub struct ColorNamePack {
    entries: BTreeMap<String, Rgba>,
}

impl ColorNamePack {
    pub fn load(path: &Path) -> Result<Self, BogaeError> {
        let raw = fs::read_to_string(path).map_err(|e| BogaeError::ColorPackLoad {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        let json: JsonValue =
            serde_json::from_str(&raw).map_err(|e| BogaeError::ColorPackLoad {
                path: path.to_path_buf(),
                message: e.to_string(),
            })?;
        let entries = json
            .get("entries")
            .and_then(|value| value.as_array())
            .ok_or_else(|| BogaeError::ColorPackLoad {
                path: path.to_path_buf(),
                message: "entries 배열이 없습니다.".to_string(),
            })?;
        let mut map = BTreeMap::new();
        for entry in entries {
            let hex = entry
                .get("hex")
                .and_then(|value| value.as_str())
                .ok_or_else(|| BogaeError::ColorPackLoad {
                    path: path.to_path_buf(),
                    message: "hex 필드가 없습니다.".to_string(),
                })?;
            let rgba = parse_hex_color(hex).ok_or_else(|| BogaeError::ColorPackLoad {
                path: path.to_path_buf(),
                message: format!("hex 형식 오류: {}", hex),
            })?;
            collect_names(entry.get("en"), &rgba, &mut map);
            collect_names(entry.get("ko"), &rgba, &mut map);
        }
        Ok(Self { entries: map })
    }

    pub fn lookup(&self, name: &str) -> Option<Rgba> {
        let key = normalize_name(name);
        self.entries.get(&key).copied()
    }
}

#[derive(Clone, Debug)]
pub struct BogaeDrawListV1 {
    pub width_px: u32,
    pub height_px: u32,
    pub cmds: Vec<BogaeCmd>,
}


#[derive(Clone, Debug)]
pub enum BogaeCmd {
    Clear {
        color: Rgba,
        aa: bool,
    },
    RectFill {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Rgba,
        aa: bool,
    },
    RectStroke {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        thickness: f32,
        color: Rgba,
        aa: bool,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        thickness: f32,
        color: Rgba,
        aa: bool,
    },
    Text {
        x: f32,
        y: f32,
        size_px: f32,
        color: Rgba,
        text: String,
        aa: bool,
    },
    Sprite {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        tint: Rgba,
        asset: AssetRefV1,
        aa: bool,
    },
    CircleFill {
        cx: f32,
        cy: f32,
        r: f32,
        color: Rgba,
        aa: bool,
    },
    CircleStroke {
        cx: f32,
        cy: f32,
        r: f32,
        thickness: f32,
        color: Rgba,
        aa: bool,
    },
    ArcStroke {
        cx: f32,
        cy: f32,
        r: f32,
        start_turn: f32,
        sweep_turn: f32,
        thickness: f32,
        color: Rgba,
        aa: bool,
    },
    CurveCubicStroke {
        p0x: f32,
        p0y: f32,
        p1x: f32,
        p1y: f32,
        p2x: f32,
        p2y: f32,
        p3x: f32,
        p3y: f32,
        thickness: f32,
        color: Rgba,
        aa: bool,
    },
}

#[derive(Clone, Debug)]
pub struct AssetRefV1 {
    pub uri: String,
    pub hash_kind: u8,
    pub hash32: Option<[u8; 32]>,
}

#[derive(Debug)]
pub enum BogaeError {
    NonIntPixel {
        field: String,
        value: Fixed64,
    },
    BadFieldType {
        field: String,
        expected: &'static str,
    },
    MissingField {
        field: String,
    },
    ItemKindInvalid {
        field: String,
        kind: String,
    },
    ItemFieldMissing {
        field: String,
    },
    ChannelTypeInvalid {
        channel: String,
        expected: &'static str,
    },
    ColorPackLoad {
        path: PathBuf,
        message: String,
    },
    ColorPackNotFound {
        tried: Vec<PathBuf>,
    },
    InvalidColorHex {
        value: String,
    },
    UnknownColorName {
        value: String,
    },
    DetbinParse {
        message: String,
    },
    Bdl2Parse {
        code: &'static str,
        message: String,
    },
    CmdCap {
        cap: u32,
        cmd_count: u32,
    },
}

impl BogaeError {
    pub fn code(&self) -> &'static str {
        match self {
            BogaeError::NonIntPixel { .. } => "E_BOGAE_NON_INT_PIXEL",
            BogaeError::BadFieldType { .. } => "E_BOGAE_BAD_FIELD_TYPE",
            BogaeError::MissingField { .. } => "E_BOGAE_MISSING_FIELD",
            BogaeError::ItemKindInvalid { .. } => "E_BOGAE_ITEM_KIND_INVALID",
            BogaeError::ItemFieldMissing { .. } => "E_BOGAE_ITEM_FIELD_MISSING",
            BogaeError::ChannelTypeInvalid { .. } => "E_BOGAE_CHANNEL_TYPE_INVALID",
            BogaeError::ColorPackLoad { .. } => "E_BOGAE_COLOR_PACK_LOAD",
            BogaeError::ColorPackNotFound { .. } => "E_BOGAE_COLOR_PACK_MISSING",
            BogaeError::InvalidColorHex { .. } => "E_BOGAE_COLOR_INVALID",
            BogaeError::UnknownColorName { .. } => "E_BOGAE_COLOR_UNKNOWN",
            BogaeError::DetbinParse { .. } => "E_BOGAE_DETBIN_PARSE",
            BogaeError::Bdl2Parse { code, .. } => code,
            BogaeError::CmdCap { .. } => "E_BOGAE_CMD_CAP",
        }
    }

    pub fn message(&self) -> String {
        match self {
            BogaeError::NonIntPixel { field, value } => {
                format!("픽셀 필드는 정수여야 합니다: {}={}", field, value.format())
            }
            BogaeError::BadFieldType { field, expected } => {
                format!(
                    "보개 필드 타입이 맞지 않습니다: {} ({} 필요)",
                    field, expected
                )
            }
            BogaeError::MissingField { field } => {
                format!("보개 필드가 없습니다: {}", field)
            }
            BogaeError::ItemKindInvalid { field, kind } => {
                format!("보개 항목 종류가 올바르지 않습니다: {}={}", field, kind)
            }
            BogaeError::ItemFieldMissing { field } => {
                format!("보개 항목 필수 필드가 없습니다: {}", field)
            }
            BogaeError::ChannelTypeInvalid { channel, expected } => {
                format!(
                    "보개 채널 타입이 올바르지 않습니다: {} ({} 필요)",
                    channel, expected
                )
            }
            BogaeError::ColorPackLoad { path, message } => {
                format!("색 이름팩 로드 실패: {} ({})", path.display(), message)
            }
            BogaeError::ColorPackNotFound { tried } => {
                let list = tried
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("색 이름팩을 찾을 수 없습니다: {}", list)
            }
            BogaeError::InvalidColorHex { value } => {
                format!("색 hex 형식이 올바르지 않습니다: {}", value)
            }
            BogaeError::UnknownColorName { value } => {
                format!("알 수 없는 색 이름입니다: {}", value)
            }
            BogaeError::DetbinParse { message } => {
                format!("보개 detbin 파싱 오류: {}", message)
            }
            BogaeError::Bdl2Parse { message, .. } => message.clone(),
            BogaeError::CmdCap { cap, cmd_count } => {
                format!(
                    "보개 cmd_count 상한 초과 cmd_count={} cap={}",
                    cmd_count, cap
                )
            }
        }
    }
}


pub fn default_css4_pack_paths() -> Vec<PathBuf> {
    let mut paths = BTreeSet::new();
    let names = [
        "COLOR_NAME_PACK_CSS4_V1.detjson",
        "ColorNamePack_CSS4_V1.detjson",
    ];
    let mut roots = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("docs/ssot/gaji"));
        roots.push(cwd.join("gaji"));
    }
    if let Some(repo_root) = repo_root_dir() {
        roots.push(repo_root.join("docs/ssot/gaji"));
        roots.push(repo_root.join("gaji"));
    }

    for root in &roots {
        for name in &names {
            paths.insert(
                root.join("ddn.std.colors")
                    .join("쓸감")
                    .join("색")
                    .join(name),
            );
        }
        if root.exists() {
            for name in &names {
                collect_named_files(root, name, &mut paths);
            }
        }
    }

    paths.into_iter().collect()
}

pub fn load_css4_pack() -> Result<ColorNamePack, BogaeError> {
    let tried = default_css4_pack_paths();
    for path in &tried {
        if path.exists() {
            return ColorNamePack::load(path);
        }
    }
    Err(BogaeError::ColorPackNotFound { tried })
}

fn collect_named_files(root: &Path, target: &str, out: &mut BTreeSet<PathBuf>) {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_named_files(&path, target, out);
        } else if path.file_name().map_or(false, |name| name == target) {
            out.insert(path);
        }
    }
}

fn repo_root_dir() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    let anchor = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    #[cfg(not(debug_assertions))]
    let anchor = std::env::current_exe().ok()?;
    anchor.parent().map(Path::to_path_buf)
}


pub fn canonicalize_color(value: &str, pack: Option<&ColorNamePack>) -> Result<Rgba, BogaeError> {
    let trimmed = value.trim();
    if trimmed.starts_with('#') {
        return parse_hex_color(trimmed).ok_or_else(|| BogaeError::InvalidColorHex {
            value: trimmed.to_string(),
        });
    }
    let Some(pack) = pack else {
        return Err(BogaeError::ColorPackNotFound {
            tried: default_css4_pack_paths(),
        });
    };
    pack.lookup(trimmed)
        .ok_or_else(|| BogaeError::UnknownColorName {
            value: trimmed.to_string(),
        })
}

pub fn encode_drawlist_detbin(drawlist: &BogaeDrawListV1) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"BDL1");
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&drawlist.width_px.to_le_bytes());
    out.extend_from_slice(&drawlist.height_px.to_le_bytes());
    out.extend_from_slice(&(drawlist.cmds.len() as u32).to_le_bytes());

    for cmd in &drawlist.cmds {
        match cmd {
            BogaeCmd::Clear { color, .. } => {
                out.push(0x01);
                push_rgba(&mut out, *color);
            }
            BogaeCmd::RectFill {
                x, y, w, h, color, ..
            } => {
                out.push(0x02);
                push_i32(&mut out, round_f32_to_i32(*x));
                push_i32(&mut out, round_f32_to_i32(*y));
                push_i32(&mut out, round_f32_to_i32(*w));
                push_i32(&mut out, round_f32_to_i32(*h));
                push_rgba(&mut out, *color);
            }
            BogaeCmd::RectStroke {
                x,
                y,
                w,
                h,
                thickness,
                color,
                ..
            } => {
                out.push(0x03);
                push_i32(&mut out, round_f32_to_i32(*x));
                push_i32(&mut out, round_f32_to_i32(*y));
                push_i32(&mut out, round_f32_to_i32(*w));
                push_i32(&mut out, round_f32_to_i32(*h));
                push_i32(&mut out, round_f32_to_i32(*thickness));
                push_rgba(&mut out, *color);
            }
            BogaeCmd::Line {
                x1,
                y1,
                x2,
                y2,
                thickness,
                color,
                ..
            } => {
                out.push(0x04);
                push_i32(&mut out, round_f32_to_i32(*x1));
                push_i32(&mut out, round_f32_to_i32(*y1));
                push_i32(&mut out, round_f32_to_i32(*x2));
                push_i32(&mut out, round_f32_to_i32(*y2));
                push_i32(&mut out, round_f32_to_i32(*thickness));
                push_rgba(&mut out, *color);
            }
            BogaeCmd::Text {
                x,
                y,
                size_px,
                color,
                text,
                ..
            } => {
                out.push(0x05);
                push_i32(&mut out, round_f32_to_i32(*x));
                push_i32(&mut out, round_f32_to_i32(*y));
                push_i32(&mut out, round_f32_to_i32(*size_px));
                push_rgba(&mut out, *color);
                push_str(&mut out, text);
            }
            BogaeCmd::Sprite {
                x,
                y,
                w,
                h,
                tint,
                asset,
                ..
            } => {
                out.push(0x06);
                push_i32(&mut out, round_f32_to_i32(*x));
                push_i32(&mut out, round_f32_to_i32(*y));
                push_i32(&mut out, round_f32_to_i32(*w));
                push_i32(&mut out, round_f32_to_i32(*h));
                push_rgba(&mut out, *tint);
                push_str(&mut out, &asset.uri);
                out.push(asset.hash_kind);
                if asset.hash_kind == 1 {
                    if let Some(hash) = &asset.hash32 {
                        out.extend_from_slice(hash);
                    } else {
                        out.extend_from_slice(&[0u8; 32]);
                    }
                }
            }
            BogaeCmd::CircleFill {
                cx, cy, r, color, ..
            } => {
                out.push(0x02);
                let cx = round_f32_to_i32(*cx);
                let cy = round_f32_to_i32(*cy);
                let r = round_f32_to_i32(*r);
                push_i32(&mut out, cx - r);
                push_i32(&mut out, cy - r);
                push_i32(&mut out, r * 2);
                push_i32(&mut out, r * 2);
                push_rgba(&mut out, *color);
            }
            BogaeCmd::CircleStroke {
                cx,
                cy,
                r,
                thickness,
                color,
                ..
            } => {
                out.push(0x03);
                let cx = round_f32_to_i32(*cx);
                let cy = round_f32_to_i32(*cy);
                let r = round_f32_to_i32(*r);
                push_i32(&mut out, cx - r);
                push_i32(&mut out, cy - r);
                push_i32(&mut out, r * 2);
                push_i32(&mut out, r * 2);
                push_i32(&mut out, round_f32_to_i32(*thickness));
                push_rgba(&mut out, *color);
            }
            BogaeCmd::ArcStroke {
                cx,
                cy,
                r,
                start_turn,
                sweep_turn,
                thickness,
                color,
                ..
            } => {
                let start = (*start_turn as f64) * std::f64::consts::PI * 2.0;
                let end = start + (*sweep_turn as f64) * std::f64::consts::PI * 2.0;
                let cx = *cx as f64;
                let cy = *cy as f64;
                let r = *r as f64;
                let x1 = (cx + r * start.cos()).round() as i32;
                let y1 = (cy + r * start.sin()).round() as i32;
                let x2 = (cx + r * end.cos()).round() as i32;
                let y2 = (cy + r * end.sin()).round() as i32;
                out.push(0x04);
                push_i32(&mut out, x1);
                push_i32(&mut out, y1);
                push_i32(&mut out, x2);
                push_i32(&mut out, y2);
                push_i32(&mut out, round_f32_to_i32(*thickness));
                push_rgba(&mut out, *color);
            }
            BogaeCmd::CurveCubicStroke {
                p0x,
                p0y,
                p3x,
                p3y,
                thickness,
                color,
                ..
            } => {
                out.push(0x04);
                push_i32(&mut out, round_f32_to_i32(*p0x));
                push_i32(&mut out, round_f32_to_i32(*p0y));
                push_i32(&mut out, round_f32_to_i32(*p3x));
                push_i32(&mut out, round_f32_to_i32(*p3y));
                push_i32(&mut out, round_f32_to_i32(*thickness));
                push_rgba(&mut out, *color);
            }
        }
    }

    out
}

pub fn encode_drawlist_detbin_bdl2(drawlist: &BogaeDrawListV1) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"BDL2");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&drawlist.width_px.to_le_bytes());
    out.extend_from_slice(&drawlist.height_px.to_le_bytes());
    out.push(8u8);
    out.push(0u8);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(drawlist.cmds.len() as u32).to_le_bytes());

    for cmd in &drawlist.cmds {
        match cmd {
            BogaeCmd::Clear { color, aa } => {
                out.push(0x01);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_rgba(&mut out, *color);
            }
            BogaeCmd::RectFill {
                x,
                y,
                w,
                h,
                color,
                aa,
            } => {
                out.push(0x02);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *x);
                push_q24_8(&mut out, *y);
                push_q24_8(&mut out, *w);
                push_q24_8(&mut out, *h);
                push_rgba(&mut out, *color);
            }
            BogaeCmd::RectStroke {
                x,
                y,
                w,
                h,
                thickness,
                color,
                aa,
            } => {
                out.push(0x03);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *x);
                push_q24_8(&mut out, *y);
                push_q24_8(&mut out, *w);
                push_q24_8(&mut out, *h);
                push_q24_8(&mut out, *thickness);
                push_rgba(&mut out, *color);
            }
            BogaeCmd::Line {
                x1,
                y1,
                x2,
                y2,
                thickness,
                color,
                aa,
            } => {
                out.push(0x04);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *x1);
                push_q24_8(&mut out, *y1);
                push_q24_8(&mut out, *x2);
                push_q24_8(&mut out, *y2);
                push_q24_8(&mut out, *thickness);
                push_rgba(&mut out, *color);
            }
            BogaeCmd::Text {
                x,
                y,
                size_px,
                color,
                text,
                aa,
            } => {
                out.push(0x05);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *x);
                push_q24_8(&mut out, *y);
                push_q24_8(&mut out, *size_px);
                push_rgba(&mut out, *color);
                push_str(&mut out, text);
            }
            BogaeCmd::Sprite {
                x,
                y,
                w,
                h,
                tint,
                asset,
                aa,
            } => {
                out.push(0x06);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *x);
                push_q24_8(&mut out, *y);
                push_q24_8(&mut out, *w);
                push_q24_8(&mut out, *h);
                push_rgba(&mut out, *tint);
                push_str(&mut out, &asset.uri);
                out.push(asset.hash_kind);
                if asset.hash_kind == 1 {
                    if let Some(hash) = &asset.hash32 {
                        out.extend_from_slice(hash);
                    } else {
                        out.extend_from_slice(&[0u8; 32]);
                    }
                }
            }
            BogaeCmd::CircleFill {
                cx,
                cy,
                r,
                color,
                aa,
            } => {
                out.push(0x07);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *cx);
                push_q24_8(&mut out, *cy);
                push_q24_8(&mut out, *r);
                push_rgba(&mut out, *color);
            }
            BogaeCmd::CircleStroke {
                cx,
                cy,
                r,
                thickness,
                color,
                aa,
            } => {
                out.push(0x08);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *cx);
                push_q24_8(&mut out, *cy);
                push_q24_8(&mut out, *r);
                push_q24_8(&mut out, *thickness);
                push_rgba(&mut out, *color);
            }
            BogaeCmd::ArcStroke {
                cx,
                cy,
                r,
                start_turn,
                sweep_turn,
                thickness,
                color,
                aa,
            } => {
                out.push(0x09);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *cx);
                push_q24_8(&mut out, *cy);
                push_q24_8(&mut out, *r);
                push_q24_8(&mut out, *start_turn);
                push_q24_8(&mut out, *sweep_turn);
                push_q24_8(&mut out, *thickness);
                push_rgba(&mut out, *color);
            }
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
            } => {
                out.push(0x0A);
                out.push(if *aa { 0x01 } else { 0x00 });
                push_q24_8(&mut out, *p0x);
                push_q24_8(&mut out, *p0y);
                push_q24_8(&mut out, *p1x);
                push_q24_8(&mut out, *p1y);
                push_q24_8(&mut out, *p2x);
                push_q24_8(&mut out, *p2y);
                push_q24_8(&mut out, *p3x);
                push_q24_8(&mut out, *p3y);
                push_q24_8(&mut out, *thickness);
                push_rgba(&mut out, *color);
            }
        }
    }

    out
}

pub fn hash_drawlist_detbin(bytes: &[u8]) -> String {
    let digest = blake3::hash(bytes);
    format!("blake3:{}", digest.to_hex())
}

pub fn decode_drawlist_detbin(bytes: &[u8]) -> Result<BogaeDrawListV1, BogaeError> {
    let mut idx = 0usize;
    let magic = take_bytes(bytes, &mut idx, 4)?;
    if magic != b"BDL1" {
        return Err(BogaeError::DetbinParse {
            message: "magic이 BDL1이 아님".to_string(),
        });
    }
    let version = read_u32(bytes, &mut idx)?;
    if version != 1 {
        return Err(BogaeError::DetbinParse {
            message: format!("지원하지 않는 버전: {}", version),
        });
    }
    let width = read_u32(bytes, &mut idx)?;
    let height = read_u32(bytes, &mut idx)?;
    let cmd_count = read_u32(bytes, &mut idx)? as usize;
    let mut cmds = Vec::with_capacity(cmd_count);
    for _ in 0..cmd_count {
        let kind = read_u8(bytes, &mut idx)?;
        let cmd = match kind {
            0x01 => {
                let color = read_rgba(bytes, &mut idx)?;
                BogaeCmd::Clear { color, aa: false }
            }
            0x02 => {
                let x = read_i32(bytes, &mut idx)?;
                let y = read_i32(bytes, &mut idx)?;
                let w = read_i32(bytes, &mut idx)?;
                let h = read_i32(bytes, &mut idx)?;
                let color = read_rgba(bytes, &mut idx)?;
                BogaeCmd::RectFill {
                    x: x as f32,
                    y: y as f32,
                    w: w as f32,
                    h: h as f32,
                    color,
                    aa: false,
                }
            }
            0x03 => {
                let x = read_i32(bytes, &mut idx)?;
                let y = read_i32(bytes, &mut idx)?;
                let w = read_i32(bytes, &mut idx)?;
                let h = read_i32(bytes, &mut idx)?;
                let thickness = read_i32(bytes, &mut idx)?;
                let color = read_rgba(bytes, &mut idx)?;
                BogaeCmd::RectStroke {
                    x: x as f32,
                    y: y as f32,
                    w: w as f32,
                    h: h as f32,
                    thickness: thickness as f32,
                    color,
                    aa: false,
                }
            }
            0x04 => {
                let x1 = read_i32(bytes, &mut idx)?;
                let y1 = read_i32(bytes, &mut idx)?;
                let x2 = read_i32(bytes, &mut idx)?;
                let y2 = read_i32(bytes, &mut idx)?;
                let thickness = read_i32(bytes, &mut idx)?;
                let color = read_rgba(bytes, &mut idx)?;
                BogaeCmd::Line {
                    x1: x1 as f32,
                    y1: y1 as f32,
                    x2: x2 as f32,
                    y2: y2 as f32,
                    thickness: thickness as f32,
                    color,
                    aa: false,
                }
            }
            0x05 => {
                let x = read_i32(bytes, &mut idx)?;
                let y = read_i32(bytes, &mut idx)?;
                let size_px = read_i32(bytes, &mut idx)?;
                let color = read_rgba(bytes, &mut idx)?;
                let text = read_string(bytes, &mut idx)?;
                BogaeCmd::Text {
                    x: x as f32,
                    y: y as f32,
                    size_px: size_px as f32,
                    color,
                    text,
                    aa: false,
                }
            }
            0x06 => {
                let x = read_i32(bytes, &mut idx)?;
                let y = read_i32(bytes, &mut idx)?;
                let w = read_i32(bytes, &mut idx)?;
                let h = read_i32(bytes, &mut idx)?;
                let tint = read_rgba(bytes, &mut idx)?;
                let uri = read_string(bytes, &mut idx)?;
                let hash_kind = read_u8(bytes, &mut idx)?;
                let hash32 = if hash_kind == 1 {
                    Some(read_hash32(bytes, &mut idx)?)
                } else {
                    None
                };
                BogaeCmd::Sprite {
                    x: x as f32,
                    y: y as f32,
                    w: w as f32,
                    h: h as f32,
                    tint,
                    asset: AssetRefV1 {
                        uri,
                        hash_kind,
                        hash32,
                    },
                    aa: false,
                }
            }
            other => {
                return Err(BogaeError::DetbinParse {
                    message: format!("알 수 없는 cmd kind: 0x{:02x}", other),
                })
            }
        };
        cmds.push(cmd);
    }
    if idx != bytes.len() {
        return Err(BogaeError::DetbinParse {
            message: "detbin 뒤에 여분 바이트가 있음".to_string(),
        });
    }
    Ok(BogaeDrawListV1 {
        width_px: width,
        height_px: height,
        cmds,
    })
}

pub fn decode_drawlist_detbin_bdl2(bytes: &[u8]) -> Result<BogaeDrawListV1, BogaeError> {
    let mut idx = 0usize;
    let magic = take_bytes_bdl2(bytes, &mut idx, 4)?;
    if magic != b"BDL2" {
        return Err(BogaeError::Bdl2Parse {
            code: "E_BDL2_MAGIC",
            message: "magic이 BDL2가 아님".to_string(),
        });
    }
    let version = read_u32_bdl2(bytes, &mut idx)?;
    if version != 2 {
        return Err(BogaeError::Bdl2Parse {
            code: "E_BDL2_VERSION",
            message: format!("지원하지 않는 버전: {}", version),
        });
    }
    let width = read_u32_bdl2(bytes, &mut idx)?;
    let height = read_u32_bdl2(bytes, &mut idx)?;
    let fixed_q = read_u8_bdl2(bytes, &mut idx)?;
    if fixed_q != 8 {
        return Err(BogaeError::Bdl2Parse {
            code: "E_BDL2_FIXED_Q",
            message: format!("fixed_q가 8이 아님: {}", fixed_q),
        });
    }
    let flags = read_u8_bdl2(bytes, &mut idx)?;
    if flags != 0 {
        return Err(BogaeError::Bdl2Parse {
            code: "E_BDL2_FLAGS",
            message: format!("reserved flags가 0이 아님: {}", flags),
        });
    }
    let _reserved = read_u16_bdl2(bytes, &mut idx)?;
    let cmd_count = read_u32_bdl2(bytes, &mut idx)? as usize;
    let mut cmds = Vec::with_capacity(cmd_count);
    for _ in 0..cmd_count {
        let kind = read_u8_bdl2(bytes, &mut idx)?;
        let cmd_flags = read_u8_bdl2(bytes, &mut idx)?;
        if cmd_flags & 0xFE != 0 {
            return Err(BogaeError::Bdl2Parse {
                code: "E_BDL2_FLAGS",
                message: format!("cmd flags가 0이 아님: {}", cmd_flags),
            });
        }
        let aa = (cmd_flags & 0x01) != 0;
        let cmd = match kind {
            0x01 => {
                let color = read_rgba_bdl2(bytes, &mut idx)?;
                BogaeCmd::Clear { color, aa }
            }
            0x02 => {
                let x = read_q24_8_f32(bytes, &mut idx, "x")?;
                let y = read_q24_8_f32(bytes, &mut idx, "y")?;
                let w = read_q24_8_f32(bytes, &mut idx, "w")?;
                let h = read_q24_8_f32(bytes, &mut idx, "h")?;
                let color = read_rgba_bdl2(bytes, &mut idx)?;
                BogaeCmd::RectFill {
                    x,
                    y,
                    w,
                    h,
                    color,
                    aa,
                }
            }
            0x03 => {
                let x = read_q24_8_f32(bytes, &mut idx, "x")?;
                let y = read_q24_8_f32(bytes, &mut idx, "y")?;
                let w = read_q24_8_f32(bytes, &mut idx, "w")?;
                let h = read_q24_8_f32(bytes, &mut idx, "h")?;
                let thickness = read_q24_8_f32(bytes, &mut idx, "thickness")?;
                let color = read_rgba_bdl2(bytes, &mut idx)?;
                BogaeCmd::RectStroke {
                    x,
                    y,
                    w,
                    h,
                    thickness,
                    color,
                    aa,
                }
            }
            0x04 => {
                let x1 = read_q24_8_f32(bytes, &mut idx, "x1")?;
                let y1 = read_q24_8_f32(bytes, &mut idx, "y1")?;
                let x2 = read_q24_8_f32(bytes, &mut idx, "x2")?;
                let y2 = read_q24_8_f32(bytes, &mut idx, "y2")?;
                let thickness = read_q24_8_f32(bytes, &mut idx, "thickness")?;
                let color = read_rgba_bdl2(bytes, &mut idx)?;
                BogaeCmd::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    thickness,
                    color,
                    aa,
                }
            }
            0x05 => {
                let x = read_q24_8_f32(bytes, &mut idx, "x")?;
                let y = read_q24_8_f32(bytes, &mut idx, "y")?;
                let size_px = read_q24_8_f32(bytes, &mut idx, "size")?;
                let color = read_rgba_bdl2(bytes, &mut idx)?;
                let text = read_string_bdl2(bytes, &mut idx)?;
                BogaeCmd::Text {
                    x,
                    y,
                    size_px,
                    color,
                    text,
                    aa,
                }
            }
            0x06 => {
                let x = read_q24_8_f32(bytes, &mut idx, "x")?;
                let y = read_q24_8_f32(bytes, &mut idx, "y")?;
                let w = read_q24_8_f32(bytes, &mut idx, "w")?;
                let h = read_q24_8_f32(bytes, &mut idx, "h")?;
                let tint = read_rgba_bdl2(bytes, &mut idx)?;
                let uri = read_string_bdl2(bytes, &mut idx)?;
                let hash_kind = read_u8_bdl2(bytes, &mut idx)?;
                let hash32 = if hash_kind == 1 {
                    Some(read_hash32_bdl2(bytes, &mut idx)?)
                } else {
                    None
                };
                BogaeCmd::Sprite {
                    x,
                    y,
                    w,
                    h,
                    tint,
                    asset: AssetRefV1 {
                        uri,
                        hash_kind,
                        hash32,
                    },
                    aa,
                }
            }
            0x07 => {
                let cx = read_q24_8_f32(bytes, &mut idx, "cx")?;
                let cy = read_q24_8_f32(bytes, &mut idx, "cy")?;
                let r = read_q24_8_f32(bytes, &mut idx, "r")?;
                let color = read_rgba_bdl2(bytes, &mut idx)?;
                BogaeCmd::CircleFill {
                    cx,
                    cy,
                    r,
                    color,
                    aa,
                }
            }
            0x08 => {
                let cx = read_q24_8_f32(bytes, &mut idx, "cx")?;
                let cy = read_q24_8_f32(bytes, &mut idx, "cy")?;
                let r = read_q24_8_f32(bytes, &mut idx, "r")?;
                let thickness = read_q24_8_f32(bytes, &mut idx, "thickness")?;
                let color = read_rgba_bdl2(bytes, &mut idx)?;
                BogaeCmd::CircleStroke {
                    cx,
                    cy,
                    r,
                    thickness,
                    color,
                    aa,
                }
            }
            0x09 => {
                let cx = read_q24_8_f32(bytes, &mut idx, "cx")?;
                let cy = read_q24_8_f32(bytes, &mut idx, "cy")?;
                let r = read_q24_8_f32(bytes, &mut idx, "r")?;
                let start_turn = read_q24_8_f32(bytes, &mut idx, "start_turn")?;
                let sweep_turn = read_q24_8_f32(bytes, &mut idx, "sweep_turn")?;
                let thickness = read_q24_8_f32(bytes, &mut idx, "thickness")?;
                let color = read_rgba_bdl2(bytes, &mut idx)?;
                BogaeCmd::ArcStroke {
                    cx,
                    cy,
                    r,
                    start_turn,
                    sweep_turn,
                    thickness,
                    color,
                    aa,
                }
            }
            0x0A => {
                let p0x = read_q24_8_f32(bytes, &mut idx, "p0x")?;
                let p0y = read_q24_8_f32(bytes, &mut idx, "p0y")?;
                let p1x = read_q24_8_f32(bytes, &mut idx, "p1x")?;
                let p1y = read_q24_8_f32(bytes, &mut idx, "p1y")?;
                let p2x = read_q24_8_f32(bytes, &mut idx, "p2x")?;
                let p2y = read_q24_8_f32(bytes, &mut idx, "p2y")?;
                let p3x = read_q24_8_f32(bytes, &mut idx, "p3x")?;
                let p3y = read_q24_8_f32(bytes, &mut idx, "p3y")?;
                let thickness = read_q24_8_f32(bytes, &mut idx, "thickness")?;
                let color = read_rgba_bdl2(bytes, &mut idx)?;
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
                }
            }
            other => {
                return Err(BogaeError::Bdl2Parse {
                    code: "E_BDL2_CMD_KIND",
                    message: format!("알 수 없는 cmd kind: 0x{:02x}", other),
                })
            }
        };
        cmds.push(cmd);
    }
    if idx != bytes.len() {
        return Err(BogaeError::Bdl2Parse {
            code: "E_BDL2_TRAILING",
            message: "detbin 뒤에 여분 바이트가 있음".to_string(),
        });
    }
    Ok(BogaeDrawListV1 {
        width_px: width,
        height_px: height,
        cmds,
    })
}

pub fn decode_drawlist_detbin_any(
    bytes: &[u8],
) -> Result<(BogaeDrawListV1, BogaeCodec), BogaeError> {
    if bytes.len() < 4 {
        return Err(BogaeError::DetbinParse {
            message: "detbin 길이가 부족함".to_string(),
        });
    }
    match &bytes[0..4] {
        b"BDL1" => decode_drawlist_detbin(bytes).map(|drawlist| (drawlist, BogaeCodec::Bdl1)),
        b"BDL2" => decode_drawlist_detbin_bdl2(bytes).map(|drawlist| (drawlist, BogaeCodec::Bdl2)),
        _ => Err(BogaeError::DetbinParse {
            message: "알 수 없는 detbin magic".to_string(),
        }),
    }
}


fn parse_hex_color(value: &str) -> Option<Rgba> {
    let trimmed = value.trim();
    let hex = trimmed.strip_prefix('#')?;
    let bytes = match hex.len() {
        6 => {
            let mut out = [0u8; 8];
            out[..6].copy_from_slice(hex.as_bytes());
            out[6] = b'f';
            out[7] = b'f';
            out
        }
        8 => {
            let mut out = [0u8; 8];
            out.copy_from_slice(hex.as_bytes());
            out
        }
        _ => return None,
    };

    let r = hex_pair_to_u8(&bytes[0..2])?;
    let g = hex_pair_to_u8(&bytes[2..4])?;
    let b = hex_pair_to_u8(&bytes[4..6])?;
    let a = hex_pair_to_u8(&bytes[6..8])?;
    Some(Rgba { r, g, b, a })
}

fn collect_names(source: Option<&JsonValue>, rgba: &Rgba, map: &mut BTreeMap<String, Rgba>) {
    let Some(list) = source.and_then(|value| value.as_array()) else {
        return;
    };
    for name in list {
        let Some(text) = name.as_str() else {
            continue;
        };
        let key = normalize_name(text);
        map.insert(key, *rgba);
    }
}

fn normalize_name(name: &str) -> String {
    name.trim().to_lowercase()
}

fn hex_pair_to_u8(pair: &[u8]) -> Option<u8> {
    let text = std::str::from_utf8(pair).ok()?;
    u8::from_str_radix(text, 16).ok()
}

fn push_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn round_half_away_from_zero(value: f64) -> i32 {
    if value.is_sign_negative() {
        -((value.abs() + 0.5).floor() as i32)
    } else {
        (value + 0.5).floor() as i32
    }
}

fn round_f32_to_i32(value: f32) -> i32 {
    round_half_away_from_zero(value as f64)
}

fn q24_8_from_f32(value: f32) -> i32 {
    round_half_away_from_zero((value as f64) * 256.0)
}

fn push_q24_8(out: &mut Vec<u8>, value: f32) {
    let raw = q24_8_from_f32(value);
    out.extend_from_slice(&raw.to_le_bytes());
}

fn push_rgba(out: &mut Vec<u8>, color: Rgba) {
    out.push(color.r);
    out.push(color.g);
    out.push(color.b);
    out.push(color.a);
}

fn push_str(out: &mut Vec<u8>, text: &str) {
    let bytes = text.as_bytes();
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn take_bytes<'a>(bytes: &'a [u8], idx: &mut usize, len: usize) -> Result<&'a [u8], BogaeError> {
    let end = idx.saturating_add(len);
    if end > bytes.len() {
        return Err(BogaeError::DetbinParse {
            message: "detbin 길이가 부족함".to_string(),
        });
    }
    let out = &bytes[*idx..end];
    *idx = end;
    Ok(out)
}

fn take_bytes_bdl2<'a>(
    bytes: &'a [u8],
    idx: &mut usize,
    len: usize,
) -> Result<&'a [u8], BogaeError> {
    let end = idx.saturating_add(len);
    if end > bytes.len() {
        return Err(BogaeError::Bdl2Parse {
            code: "E_BDL2_TRUNCATED",
            message: "detbin 길이가 부족함".to_string(),
        });
    }
    let out = &bytes[*idx..end];
    *idx = end;
    Ok(out)
}

fn read_u8(bytes: &[u8], idx: &mut usize) -> Result<u8, BogaeError> {
    let raw = take_bytes(bytes, idx, 1)?;
    Ok(raw[0])
}

fn read_u8_bdl2(bytes: &[u8], idx: &mut usize) -> Result<u8, BogaeError> {
    let raw = take_bytes_bdl2(bytes, idx, 1)?;
    Ok(raw[0])
}

fn read_u32(bytes: &[u8], idx: &mut usize) -> Result<u32, BogaeError> {
    let raw = take_bytes(bytes, idx, 4)?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn read_u16_bdl2(bytes: &[u8], idx: &mut usize) -> Result<u16, BogaeError> {
    let raw = take_bytes_bdl2(bytes, idx, 2)?;
    Ok(u16::from_le_bytes([raw[0], raw[1]]))
}

fn read_u32_bdl2(bytes: &[u8], idx: &mut usize) -> Result<u32, BogaeError> {
    let raw = take_bytes_bdl2(bytes, idx, 4)?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn read_i32(bytes: &[u8], idx: &mut usize) -> Result<i32, BogaeError> {
    let raw = take_bytes(bytes, idx, 4)?;
    Ok(i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn read_q24_8_f32(bytes: &[u8], idx: &mut usize, _field: &str) -> Result<f32, BogaeError> {
    let raw = read_i32_bdl2(bytes, idx)?;
    Ok((raw as f32) / 256.0)
}

fn read_i32_bdl2(bytes: &[u8], idx: &mut usize) -> Result<i32, BogaeError> {
    let raw = take_bytes_bdl2(bytes, idx, 4)?;
    Ok(i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn read_rgba(bytes: &[u8], idx: &mut usize) -> Result<Rgba, BogaeError> {
    let raw = take_bytes(bytes, idx, 4)?;
    Ok(Rgba {
        r: raw[0],
        g: raw[1],
        b: raw[2],
        a: raw[3],
    })
}

fn read_rgba_bdl2(bytes: &[u8], idx: &mut usize) -> Result<Rgba, BogaeError> {
    let raw = take_bytes_bdl2(bytes, idx, 4)?;
    Ok(Rgba {
        r: raw[0],
        g: raw[1],
        b: raw[2],
        a: raw[3],
    })
}

fn read_string(bytes: &[u8], idx: &mut usize) -> Result<String, BogaeError> {
    let len = read_u32(bytes, idx)? as usize;
    let raw = take_bytes(bytes, idx, len)?;
    String::from_utf8(raw.to_vec()).map_err(|_| BogaeError::DetbinParse {
        message: "문자열 UTF-8 디코드 실패".to_string(),
    })
}

fn read_string_bdl2(bytes: &[u8], idx: &mut usize) -> Result<String, BogaeError> {
    let len = read_u32_bdl2(bytes, idx)? as usize;
    let raw = take_bytes_bdl2(bytes, idx, len)?;
    String::from_utf8(raw.to_vec()).map_err(|_| BogaeError::Bdl2Parse {
        code: "E_BDL2_UTF8",
        message: "문자열 UTF-8 디코드 실패".to_string(),
    })
}

fn read_hash32(bytes: &[u8], idx: &mut usize) -> Result<[u8; 32], BogaeError> {
    let raw = take_bytes(bytes, idx, 32)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(raw);
    Ok(out)
}

fn read_hash32_bdl2(bytes: &[u8], idx: &mut usize) -> Result<[u8; 32], BogaeError> {
    let raw = take_bytes_bdl2(bytes, idx, 32)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(raw);
    Ok(out)
}
