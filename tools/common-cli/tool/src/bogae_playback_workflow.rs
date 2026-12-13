use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::state_trace_wire::escape_json_string_contents as escape_json_string;

#[derive(Clone, Copy, Debug)]
pub struct OverlayConfig {
    pub grid: bool,
    pub bounds: bool,
    pub delta: bool,
}

impl OverlayConfig {
    pub fn empty() -> Self {
        Self {
            grid: false,
            bounds: false,
            delta: false,
        }
    }

    pub fn from_csv(input: &str) -> Result<Self, String> {
        let mut config = Self::empty();
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("off") {
            return Ok(config);
        }
        if trimmed.eq_ignore_ascii_case("all") {
            config.grid = true;
            config.bounds = true;
            config.delta = true;
            return Ok(config);
        }
        for token in trimmed.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            match token {
                "grid" => config.grid = true,
                "bounds" => config.bounds = true,
                "delta" => config.delta = true,
                "off" => {}
                other => return Err(format!("알 수 없는 overlay 토큰: {}", other)),
            }
        }
        Ok(config)
    }

    pub fn to_detjson(&self) -> String {
        format!(
            "{{\n  \"kind\": \"bogae_overlay_v1\",\n  \"grid\": {},\n  \"bounds\": {},\n  \"delta\": {}\n}}\n",
            if self.grid { "true" } else { "false" },
            if self.bounds { "true" } else { "false" },
            if self.delta { "true" } else { "false" },
        )
    }
}

#[derive(Debug, Clone)]
pub struct PlaybackFrameMeta {
    pub madi: u64,
    pub state_hash: String,
    pub hash: String,
    pub cmd_count: u32,
    pub file: String,
}

pub fn write_manifest(
    out_dir: &Path,
    start_madi: u64,
    end_madi: u64,
    frames: &[PlaybackFrameMeta],
    codec: &str,
) -> Result<PathBuf, String> {
    let manifest_path = out_dir.join("manifest.detjson");
    let text = build_manifest_text(start_madi, end_madi, frames, codec);
    fs::write(&manifest_path, text).map_err(|e| e.to_string())?;
    Ok(manifest_path)
}

pub fn write_viewer_assets(
    out_dir: &Path,
    skin_source: Option<&Path>,
    overlay: OverlayConfig,
) -> Result<PathBuf, String> {
    let viewer_dir = out_dir.join("viewer");
    fs::create_dir_all(&viewer_dir).map_err(|e| e.to_string())?;

    let index_path = viewer_dir.join("index.html");
    let live_path = viewer_dir.join("live.html");
    let js_path = viewer_dir.join("viewer.js");
    let overlay_path = viewer_dir.join("overlay.detjson");
    fs::write(&index_path, build_index_html(false)).map_err(|e| e.to_string())?;
    fs::write(&live_path, build_index_html(true)).map_err(|e| e.to_string())?;
    fs::write(&js_path, build_viewer_js()).map_err(|e| e.to_string())?;
    fs::write(&overlay_path, overlay.to_detjson()).map_err(|e| e.to_string())?;

    let skin_target = viewer_dir.join("skin.detjson");
    if let Some(skin_path) = skin_source {
        let text = fs::read_to_string(skin_path).map_err(|e| format!("E_BOGAE_SKIN_READ {e}"))?;
        fs::write(&skin_target, &text).map_err(|e| format!("E_BOGAE_SKIN_WRITE {e}"))?;
        copy_skin_assets(&viewer_dir, skin_path, &text)?;
    } else {
        fs::write(&skin_target, build_empty_skin_text()).map_err(|e| e.to_string())?;
    }

    Ok(index_path)
}

fn build_empty_skin_text() -> &'static str {
    "{\n  \"symbols\": []\n}\n"
}

#[cfg(feature = "internal-tools")]
pub(crate) struct CommittedPlayback<'a> {
    root: &'a Path,
    frames: Vec<PlaybackFrameMeta>,
    overlay: Option<OverlayConfig>,
    last_drawlist: Option<crate::bogae_bdl::BogaeDrawListV1>,
}

#[cfg(feature = "internal-tools")]
impl<'a> CommittedPlayback<'a> {
    pub(crate) fn create(root: &'a Path, overlay: Option<OverlayConfig>) -> Result<Self, String> {
        fs::create_dir(root.join("frames")).map_err(|error| format!("E_BOGAE_PLAYBACK_INIT {error}"))?;
        Ok(Self { root, frames: Vec::new(), overlay, last_drawlist: None })
    }

    pub(crate) fn record(
        &mut self,
        madi: u64,
        state_hash: &str,
        world: &ddonirang_core::platform::NuriWorld,
    ) -> Result<(), String> {
        use crate::bogae_bdl::{BogaeCodec, CmdPolicyConfig, encode_cli_output};
        let codec = BogaeCodec::Bdl1;
        let drawlist = crate::bogae_cli_artifact::draw_list_from_world(world, codec)?;
        let (encoded, _) = encode_cli_output(drawlist, CmdPolicyConfig::none(), codec)
            .map_err(|error| error.message())?;
        let cmd_count = u32::try_from(encoded.drawlist.cmds.len())
            .map_err(|_| "E_BOGAE_PLAYBACK_COMMAND_COUNT".to_string())?;
        let file = format!("frames/{madi:06}.bdl1.detbin");
        let path = self.root.join(&file);
        use std::io::Write;
        let mut frame = fs::OpenOptions::new().write(true).create_new(true).open(&path)
            .map_err(|error| format!("E_BOGAE_PLAYBACK_FRAME {} {error}", path.display()))?;
        frame.write_all(&encoded.detbin)
            .map_err(|error| format!("E_BOGAE_PLAYBACK_FRAME {} {error}", path.display()))?;
        self.last_drawlist = Some(encoded.drawlist);
        self.frames.push(PlaybackFrameMeta {
            madi,
            state_hash: state_hash.to_owned(),
            hash: encoded.hash,
            cmd_count,
            file,
        });
        Ok(())
    }

    pub(crate) fn initialize_live_viewer(&self, overlay: OverlayConfig) -> Result<(), String> {
        write_viewer_assets(self.root, None, overlay)?;
        Ok(())
    }

    pub(crate) fn publish_manifest(&self) -> Result<(), String> {
        let first = self.frames.first().ok_or("E_BOGAE_PLAYBACK_EMPTY")?;
        let last = self.frames.last().ok_or("E_BOGAE_PLAYBACK_EMPTY")?;
        let text = build_manifest_text(first.madi, last.madi, &self.frames, "BDL1");
        crate::artifact_output::write_text_artifact_atomic(&self.root.join("manifest.detjson"), &text)
    }

    pub(crate) fn finish(&self, viewer_staged: bool) -> Result<&str, String> {
        self.publish_manifest()?;
        if !viewer_staged {
            if let Some(overlay) = self.overlay {
                write_viewer_assets(self.root, None, overlay)?;
            }
        }
        self.finish_drawlist()
    }

    pub(crate) fn finish_drawlist(&self) -> Result<&str, String> {
        let last = self.frames.last().ok_or("E_BOGAE_PLAYBACK_EMPTY")?;
        let drawlist = self.last_drawlist.as_ref().ok_or("E_BOGAE_PLAYBACK_DRAWLIST")?;
        if self.overlay.is_some() {
            let json = crate::bogae_web_drawlist::build_drawlist_json(drawlist)?;
            fs::write(self.root.join("drawlist.json"), json)
                .map_err(|error| format!("E_BOGAE_PLAYBACK_DRAWLIST_WRITE {error}"))?;
        } else {
            use crate::bogae_console_drawlist::{ConsoleRenderConfig, render_drawlist_ascii};
            let scene = render_drawlist_ascii(drawlist, ConsoleRenderConfig::default());
            fs::write(self.root.join("console.txt"), scene)
                .map_err(|error| format!("E_BOGAE_PLAYBACK_CONSOLE_WRITE {error}"))?;
        }
        Ok(&last.hash)
    }
}

fn build_manifest_text(
    start_madi: u64,
    end_madi: u64,
    frames: &[PlaybackFrameMeta],
    codec: &str,
) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"kind\": \"bogae_web_playback_v1\",\n");
    out.push_str(&format!("  \"codec\": \"{}\",\n", codec));
    out.push_str(&format!("  \"start_madi\": {},\n", start_madi));
    out.push_str(&format!("  \"end_madi\": {},\n", end_madi));
    out.push_str("  \"frames\": [\n");
    for (idx, frame) in frames.iter().enumerate() {
        out.push_str("    {\n");
        out.push_str(&format!("      \"madi\": {},\n", frame.madi));
        out.push_str(&format!(
            "      \"state_hash\": \"{}\",\n",
            escape_json_string(&frame.state_hash)
        ));
        out.push_str(&format!(
            "      \"bogae_hash\": \"{}\",\n",
            escape_json_string(&frame.hash)
        ));
        out.push_str(&format!("      \"cmd_count\": {},\n", frame.cmd_count));
        out.push_str(&format!(
            "      \"file\": \"{}\"\n",
            escape_json_string(&frame.file)
        ));
        out.push_str("    }");
        if idx + 1 < frames.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n");
    out.push_str("}\n");
    out
}

fn build_index_html(live: bool) -> String {
    let title = if live {
        "Bogae Live Viewer"
    } else {
        "Bogae Playback Viewer"
    };
    let body_attr = if live { " data-live=\"1\"" } else { "" };
    let mut html = r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>__TITLE__</title>
  <style>
    html, body {
      margin: 0;
      padding: 0;
      background: #111;
      color: #eaeaea;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace;
      height: 100%;
    }
    #root {
      display: flex;
      flex-direction: column;
      height: 100%;
    }
    #toolbar {
      display: flex;
      gap: 8px;
      align-items: center;
      padding: 10px 14px;
      background: #1b1b1b;
      border-bottom: 1px solid #333;
    }
    #toolbar button {
      background: #2d2d2d;
      color: #eaeaea;
      border: 1px solid #444;
      padding: 6px 10px;
      cursor: pointer;
    }
    #toolbar button:disabled {
      opacity: 0.5;
      cursor: default;
    }
    #toolbar input[type="range"] {
      flex: 1;
    }
    #overlay {
      display: flex;
      gap: 10px;
      align-items: center;
      font-size: 12px;
      color: #cfcfcf;
    }
    #overlay label {
      display: flex;
      gap: 4px;
      align-items: center;
      cursor: pointer;
    }
    #status {
      min-width: 160px;
      text-align: right;
      font-size: 12px;
      color: #aaa;
    }
    #stage {
      flex: 1;
      display: flex;
      align-items: center;
      justify-content: center;
      padding: 16px;
    }
    canvas {
      background: #000;
      image-rendering: pixelated;
      box-shadow: 0 16px 40px rgba(0,0,0,0.45);
    }
  </style>
</head>
<body__BODY_ATTR__>
  <div id="root">
    <div id="toolbar">
      <button id="btn-play">Play</button>
      <button id="btn-step-back">&lt;</button>
      <button id="btn-step-forward">&gt;</button>
      <input id="seek" type="range" min="0" max="0" value="0" step="1" />
      <div id="overlay">
        <label><input type="checkbox" id="ov-grid" />Grid</label>
        <label><input type="checkbox" id="ov-bounds" />Bounds</label>
        <label><input type="checkbox" id="ov-delta" />Delta</label>
      </div>
      <div id="status">madi=0</div>
    </div>
    <div id="stage">
      <canvas id="canvas"></canvas>
    </div>
  </div>
  <script src="viewer.js"></script>
</body>
</html>
"#
    .to_string();
    html = html.replace("__TITLE__", title);
    html = html.replace("__BODY_ATTR__", body_attr);
    html
}

fn build_viewer_js() -> String {
    r#"(function () {
  const canvas = document.getElementById("canvas");
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;

  const params = new URLSearchParams(window.location.search);
  const scaleRaw = params.get("scale") || "1.25";
  const scaleValue = Number(scaleRaw);
  const viewScale = Number.isFinite(scaleValue) && scaleValue > 0 ? scaleValue : 1.25;

  const state = {
    manifest: null,
    frames: [],
    current: 0,
    playing: false,
    timer: null,
    cache: new Map(),
    frameCache: new Map(),
    skin: null,
    overlay: { grid: false, bounds: false, delta: false },
    live: false,
    liveTimer: null,
    viewScale,
  };

  const btnPlay = document.getElementById("btn-play");
  const btnStepBack = document.getElementById("btn-step-back");
  const btnStepForward = document.getElementById("btn-step-forward");
  const seek = document.getElementById("seek");
  const status = document.getElementById("status");
  const ovGrid = document.getElementById("ov-grid");
  const ovBounds = document.getElementById("ov-bounds");
  const ovDelta = document.getElementById("ov-delta");
  const isLive =
    document.body.dataset.live === "1" ||
    params.get("live") === "1";
  state.live = isLive;
  const inputEndpoint = params.get("input");
  const inputKeys = new Set([
    "ArrowLeft",
    "ArrowRight",
    "ArrowDown",
    "ArrowUp",
    "Space",
    "Enter",
    "Escape",
    "KeyZ",
    "KeyX",
  ]);

  function rgbaToCss(c) {
    return `rgba(${c.r},${c.g},${c.b},${c.a / 255})`;
  }

  function snapValue(value) {
    if (!Number.isFinite(value)) {
      return 0;
    }
    return value >= 0 ? Math.floor(value + 0.5) : Math.ceil(value - 0.5);
  }

  function numeric(value) {
    return Number.isFinite(value) ? value : 0;
  }

  function applyAa(cmd, value) {
    const v = numeric(value);
    return cmd && cmd.aa ? v : snapValue(v);
  }

  function readU8(view, offset) {
    return view.getUint8(offset);
  }

  function readU16(view, offset) {
    return view.getUint16(offset, true);
  }

  function readU32(view, offset) {
    return view.getUint32(offset, true);
  }

  function readI32(view, offset) {
    return view.getInt32(offset, true);
  }

  function readString(view, offset) {
    const len = readU32(view, offset);
    offset += 4;
    const bytes = new Uint8Array(view.buffer, offset, len);
    offset += len;
    return { value: new TextDecoder("utf-8").decode(bytes), offset };
  }

  function parseBdl1(buffer) {
    const view = new DataView(buffer);
    let offset = 0;
    const magic = String.fromCharCode(
      readU8(view, 0),
      readU8(view, 1),
      readU8(view, 2),
      readU8(view, 3)
    );
    offset += 4;
    if (magic !== "BDL1") {
      throw new Error("Invalid BDL1");
    }
    const version = readU32(view, offset);
    offset += 4;
    if (version !== 1) {
      throw new Error("Unsupported BDL1 version");
    }
    const width = readU32(view, offset);
    offset += 4;
    const height = readU32(view, offset);
    offset += 4;
    const cmdCount = readU32(view, offset);
    offset += 4;

    const cmds = [];
    for (let i = 0; i < cmdCount; i += 1) {
      const tag = readU8(view, offset);
      offset += 1;
      switch (tag) {
        case 0x01: {
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "Clear", color, aa: false });
          break;
        }
        case 0x02: {
          const x = readI32(view, offset + 0);
          const y = readI32(view, offset + 4);
          const w = readI32(view, offset + 8);
          const h = readI32(view, offset + 12);
          offset += 16;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "RectFill", x, y, w, h, color, aa: false });
          break;
        }
        case 0x03: {
          const x = readI32(view, offset + 0);
          const y = readI32(view, offset + 4);
          const w = readI32(view, offset + 8);
          const h = readI32(view, offset + 12);
          const thickness = readI32(view, offset + 16);
          offset += 20;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "RectStroke", x, y, w, h, thickness, color, aa: false });
          break;
        }
        case 0x04: {
          const x1 = readI32(view, offset + 0);
          const y1 = readI32(view, offset + 4);
          const x2 = readI32(view, offset + 8);
          const y2 = readI32(view, offset + 12);
          const thickness = readI32(view, offset + 16);
          offset += 20;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "Line", x1, y1, x2, y2, thickness, color, aa: false });
          break;
        }
        case 0x05: {
          const x = readI32(view, offset + 0);
          const y = readI32(view, offset + 4);
          const size = readI32(view, offset + 8);
          offset += 12;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          const textRes = readString(view, offset);
          offset = textRes.offset;
          cmds.push({ kind: "Text", x, y, size, color, text: textRes.value, aa: false });
          break;
        }
        case 0x06: {
          const x = readI32(view, offset + 0);
          const y = readI32(view, offset + 4);
          const w = readI32(view, offset + 8);
          const h = readI32(view, offset + 12);
          offset += 16;
          const tint = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          const uriRes = readString(view, offset);
          offset = uriRes.offset;
          const hashKind = readU8(view, offset);
          offset += 1;
          if (hashKind === 1) {
            offset += 32;
          }
          cmds.push({ kind: "Sprite", x, y, w, h, tint, uri: uriRes.value, aa: false });
          break;
        }
        default:
          throw new Error(`Unknown tag ${tag}`);
      }
    }
    return { width, height, cmds };
  }

  function parseBdl2(buffer) {
    const view = new DataView(buffer);
    let offset = 0;
    const magic = String.fromCharCode(
      readU8(view, 0),
      readU8(view, 1),
      readU8(view, 2),
      readU8(view, 3)
    );
    offset += 4;
    if (magic !== "BDL2") {
      throw new Error("Invalid BDL2");
    }
    const version = readU32(view, offset);
    offset += 4;
    if (version !== 2) {
      throw new Error("Unsupported BDL2 version");
    }
    const width = readU32(view, offset);
    offset += 4;
    const height = readU32(view, offset);
    offset += 4;
    const fixedQ = readU8(view, offset);
    offset += 1;
    const flags = readU8(view, offset);
    offset += 1;
    offset += 2; // reserved
    if (fixedQ !== 8 || flags !== 0) {
      throw new Error("Unsupported BDL2 header flags");
    }
    const cmdCount = readU32(view, offset);
    offset += 4;
    const toFloat = (raw) => raw / 256.0;

    const cmds = [];
    for (let i = 0; i < cmdCount; i += 1) {
      const tag = readU8(view, offset);
      offset += 1;
      const cmdFlags = readU8(view, offset);
      offset += 1;
      if ((cmdFlags & 0xfe) !== 0) {
        throw new Error("Unsupported BDL2 cmd flags");
      }
      const aa = (cmdFlags & 0x1) !== 0;
      switch (tag) {
        case 0x01: {
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "Clear", color, aa });
          break;
        }
        case 0x02: {
          const x = toFloat(readI32(view, offset + 0));
          const y = toFloat(readI32(view, offset + 4));
          const w = toFloat(readI32(view, offset + 8));
          const h = toFloat(readI32(view, offset + 12));
          offset += 16;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "RectFill", x, y, w, h, color, aa });
          break;
        }
        case 0x03: {
          const x = toFloat(readI32(view, offset + 0));
          const y = toFloat(readI32(view, offset + 4));
          const w = toFloat(readI32(view, offset + 8));
          const h = toFloat(readI32(view, offset + 12));
          const thickness = toFloat(readI32(view, offset + 16));
          offset += 20;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "RectStroke", x, y, w, h, thickness, color, aa });
          break;
        }
        case 0x04: {
          const x1 = toFloat(readI32(view, offset + 0));
          const y1 = toFloat(readI32(view, offset + 4));
          const x2 = toFloat(readI32(view, offset + 8));
          const y2 = toFloat(readI32(view, offset + 12));
          const thickness = toFloat(readI32(view, offset + 16));
          offset += 20;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "Line", x1, y1, x2, y2, thickness, color, aa });
          break;
        }
        case 0x05: {
          const x = toFloat(readI32(view, offset + 0));
          const y = toFloat(readI32(view, offset + 4));
          const size = toFloat(readI32(view, offset + 8));
          offset += 12;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          const textRes = readString(view, offset);
          offset = textRes.offset;
          cmds.push({ kind: "Text", x, y, size, color, text: textRes.value, aa });
          break;
        }
        case 0x06: {
          const x = toFloat(readI32(view, offset + 0));
          const y = toFloat(readI32(view, offset + 4));
          const w = toFloat(readI32(view, offset + 8));
          const h = toFloat(readI32(view, offset + 12));
          offset += 16;
          const tint = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          const uriRes = readString(view, offset);
          offset = uriRes.offset;
          const hashKind = readU8(view, offset);
          offset += 1;
          if (hashKind === 1) {
            offset += 32;
          }
          cmds.push({ kind: "Sprite", x, y, w, h, tint, uri: uriRes.value, aa });
          break;
        }
        case 0x07: {
          const cx = toFloat(readI32(view, offset + 0));
          const cy = toFloat(readI32(view, offset + 4));
          const r = toFloat(readI32(view, offset + 8));
          offset += 12;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "CircleFill", cx, cy, r, color, aa });
          break;
        }
        case 0x08: {
          const cx = toFloat(readI32(view, offset + 0));
          const cy = toFloat(readI32(view, offset + 4));
          const r = toFloat(readI32(view, offset + 8));
          const thickness = toFloat(readI32(view, offset + 12));
          offset += 16;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({ kind: "CircleStroke", cx, cy, r, thickness, color, aa });
          break;
        }
        case 0x09: {
          const cx = toFloat(readI32(view, offset + 0));
          const cy = toFloat(readI32(view, offset + 4));
          const r = toFloat(readI32(view, offset + 8));
          const startTurn = toFloat(readI32(view, offset + 12));
          const sweepTurn = toFloat(readI32(view, offset + 16));
          const thickness = toFloat(readI32(view, offset + 20));
          offset += 24;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({
            kind: "ArcStroke",
            cx,
            cy,
            r,
            start_turn: startTurn,
            sweep_turn: sweepTurn,
            thickness,
            color,
            aa,
          });
          break;
        }
        case 0x0a: {
          const p0x = toFloat(readI32(view, offset + 0));
          const p0y = toFloat(readI32(view, offset + 4));
          const p1x = toFloat(readI32(view, offset + 8));
          const p1y = toFloat(readI32(view, offset + 12));
          const p2x = toFloat(readI32(view, offset + 16));
          const p2y = toFloat(readI32(view, offset + 20));
          const p3x = toFloat(readI32(view, offset + 24));
          const p3y = toFloat(readI32(view, offset + 28));
          const thickness = toFloat(readI32(view, offset + 32));
          offset += 36;
          const color = {
            r: readU8(view, offset + 0),
            g: readU8(view, offset + 1),
            b: readU8(view, offset + 2),
            a: readU8(view, offset + 3),
          };
          offset += 4;
          cmds.push({
            kind: "CurveCubicStroke",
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
          });
          break;
        }
        default:
          throw new Error(`Unknown tag ${tag}`);
      }
    }
    return { width, height, cmds };
  }

  function loadImage(src) {
    if (state.cache.has(src)) {
      return state.cache.get(src);
    }
    const promise = new Promise((resolve) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = () => resolve(null);
      img.src = src;
    });
    state.cache.set(src, promise);
    return promise;
  }

  function resolveSymbol(sym, madi) {
    if (!state.skin || !state.skin.has(sym)) {
      return null;
    }
    const entry = state.skin.get(sym);
    if (entry.frames && entry.frames.length > 0) {
      const period = Math.max(1, entry.period_ticks || 1);
      const idx = Math.floor(madi / period) % entry.frames.length;
      return entry.frames[idx];
    }
    if (entry.asset_uri) {
      return entry.asset_uri;
    }
    return null;
  }

  async function drawFrame(frame, madi) {
    canvas.width = frame.width || 1;
    canvas.height = frame.height || 1;
    if (state.viewScale !== 1) {
      canvas.style.width = `${canvas.width * state.viewScale}px`;
      canvas.style.height = `${canvas.height * state.viewScale}px`;
    } else {
      canvas.style.width = "";
      canvas.style.height = "";
    }
    ctx.clearRect(0, 0, canvas.width, canvas.height);

    for (const cmd of frame.cmds) {
      switch (cmd.kind) {
        case "Clear":
          ctx.fillStyle = rgbaToCss(cmd.color);
          ctx.fillRect(0, 0, canvas.width, canvas.height);
          break;
        case "RectFill": {
          const x = applyAa(cmd, cmd.x);
          const y = applyAa(cmd, cmd.y);
          const w = applyAa(cmd, cmd.w);
          const h = applyAa(cmd, cmd.h);
          ctx.fillStyle = rgbaToCss(cmd.color);
          ctx.fillRect(x, y, w, h);
          break;
        }
        case "RectStroke": {
          const x = applyAa(cmd, cmd.x);
          const y = applyAa(cmd, cmd.y);
          const w = applyAa(cmd, cmd.w);
          const h = applyAa(cmd, cmd.h);
          const thickness = Math.max(1, applyAa(cmd, cmd.thickness ?? 1));
          ctx.strokeStyle = rgbaToCss(cmd.color);
          ctx.lineWidth = thickness;
          ctx.strokeRect(x, y, w, h);
          break;
        }
        case "Line": {
          const x1 = applyAa(cmd, cmd.x1);
          const y1 = applyAa(cmd, cmd.y1);
          const x2 = applyAa(cmd, cmd.x2);
          const y2 = applyAa(cmd, cmd.y2);
          const thickness = Math.max(1, applyAa(cmd, cmd.thickness ?? 1));
          ctx.strokeStyle = rgbaToCss(cmd.color);
          ctx.lineWidth = thickness;
          ctx.beginPath();
          ctx.moveTo(x1, y1);
          ctx.lineTo(x2, y2);
          ctx.stroke();
          break;
        }
        case "CircleFill": {
          const cx = applyAa(cmd, cmd.cx);
          const cy = applyAa(cmd, cmd.cy);
          const r = applyAa(cmd, cmd.r);
          ctx.fillStyle = rgbaToCss(cmd.color);
          ctx.beginPath();
          ctx.arc(cx, cy, r, 0, Math.PI * 2);
          ctx.fill();
          break;
        }
        case "CircleStroke": {
          const cx = applyAa(cmd, cmd.cx);
          const cy = applyAa(cmd, cmd.cy);
          const r = applyAa(cmd, cmd.r);
          const thickness = Math.max(1, applyAa(cmd, cmd.thickness ?? 1));
          ctx.strokeStyle = rgbaToCss(cmd.color);
          ctx.lineWidth = thickness;
          ctx.beginPath();
          ctx.arc(cx, cy, r, 0, Math.PI * 2);
          ctx.stroke();
          break;
        }
        case "ArcStroke": {
          const cx = applyAa(cmd, cmd.cx);
          const cy = applyAa(cmd, cmd.cy);
          const r = applyAa(cmd, cmd.r);
          const start = applyAa(cmd, cmd.start_turn ?? 0) * Math.PI * 2;
          const sweep = applyAa(cmd, cmd.sweep_turn ?? 0) * Math.PI * 2;
          const thickness = Math.max(1, applyAa(cmd, cmd.thickness ?? 1));
          const end = start + sweep;
          ctx.strokeStyle = rgbaToCss(cmd.color);
          ctx.lineWidth = thickness;
          ctx.beginPath();
          ctx.arc(cx, cy, r, start, end, sweep < 0);
          ctx.stroke();
          break;
        }
        case "CurveCubicStroke": {
          const p0x = applyAa(cmd, cmd.p0x);
          const p0y = applyAa(cmd, cmd.p0y);
          const p1x = applyAa(cmd, cmd.p1x);
          const p1y = applyAa(cmd, cmd.p1y);
          const p2x = applyAa(cmd, cmd.p2x);
          const p2y = applyAa(cmd, cmd.p2y);
          const p3x = applyAa(cmd, cmd.p3x);
          const p3y = applyAa(cmd, cmd.p3y);
          const thickness = Math.max(1, applyAa(cmd, cmd.thickness ?? 1));
          ctx.strokeStyle = rgbaToCss(cmd.color);
          ctx.lineWidth = thickness;
          ctx.beginPath();
          ctx.moveTo(p0x, p0y);
          ctx.bezierCurveTo(p1x, p1y, p2x, p2y, p3x, p3y);
          ctx.stroke();
          break;
        }
        case "Text": {
          const x = applyAa(cmd, cmd.x);
          const y = applyAa(cmd, cmd.y);
          const size = applyAa(cmd, cmd.size_px ?? cmd.size ?? 12);
          ctx.fillStyle = rgbaToCss(cmd.color);
          ctx.font = `${size}px sans-serif`;
          ctx.textBaseline = "top";
          ctx.fillText(cmd.text, x, y);
          break;
        }
        case "Sprite": {
          const x = applyAa(cmd, cmd.x);
          const y = applyAa(cmd, cmd.y);
          const w = applyAa(cmd, cmd.w);
          const h = applyAa(cmd, cmd.h);
          const tint = cmd.tint || cmd.color;
          if (tint && tint.a === 0) {
            break;
          }
          let uri = cmd.uri;
          if (uri && uri.startsWith("sym:")) {
            const resolved = resolveSymbol(uri, madi);
            if (resolved) {
              uri = resolved;
            }
          }
          if (uri) {
            const img = await loadImage(uri);
            if (img) {
              const prevSmooth = ctx.imageSmoothingEnabled;
              ctx.imageSmoothingEnabled = !!cmd.aa;
              ctx.drawImage(img, x, y, w, h);
              ctx.imageSmoothingEnabled = prevSmooth;
              break;
            }
          }
          const fallbackTint = tint || { r: 200, g: 200, b: 200, a: 255 };
          ctx.strokeStyle = rgbaToCss(fallbackTint);
          ctx.strokeRect(x, y, w, h);
          break;
        }
        default:
          break;
      }
    }
  }

  async function loadFrameData(index) {
    if (!state.manifest) {
      return null;
    }
    if (state.frameCache.has(index)) {
      return state.frameCache.get(index);
    }
    const frameMeta = state.manifest.frames[index];
    if (!frameMeta) {
      return null;
    }
    const path = `../${frameMeta.file}`;
    const res = await fetch(path);
    const buf = await res.arrayBuffer();
    const codec = state.manifest.codec || "BDL1";
    const parsed = codec === "BDL2" ? parseBdl2(buf) : parseBdl1(buf);
    state.frameCache.set(index, parsed);
    return parsed;
  }

  async function renderCurrent() {
    if (!state.manifest) {
      return;
    }
    const frameMeta = state.manifest.frames[state.current];
    if (!frameMeta) {
      return;
    }
    const parsed = await loadFrameData(state.current);
    if (!parsed) {
      return;
    }
    let prev = null;
    if (state.overlay.delta && state.current > 0) {
      prev = await loadFrameData(state.current - 1);
    }
    await drawFrame(parsed, frameMeta.madi);
    drawOverlay(parsed, prev);
    const liveLabel = state.live ? " live" : "";
    status.textContent = `madi=${frameMeta.madi}${liveLabel}`;
  }

  async function loadFrame(index) {
    if (!state.manifest) {
      return;
    }
    const frameMeta = state.manifest.frames[index];
    if (!frameMeta) {
      return;
    }
    state.current = index;
    seek.value = String(index);
    await loadFrameData(index);
    await renderCurrent();
  }

  function setPlaying(next) {
    state.playing = next;
    btnPlay.textContent = next ? "Pause" : "Play";
    if (next) {
      state.timer = setInterval(() => {
        step(1);
      }, 150);
    } else if (state.timer) {
      clearInterval(state.timer);
      state.timer = null;
    }
  }

  async function step(delta) {
    if (!state.manifest) {
      return;
    }
    const maxIndex = state.manifest.frames.length - 1;
    const next = Math.min(maxIndex, Math.max(0, state.current + delta));
    await loadFrame(next);
  }

  async function loadSkin() {
    try {
      const res = await fetch("skin.detjson");
      if (!res.ok) {
        return;
      }
      const json = await res.json();
      if (!json || !Array.isArray(json.symbols)) {
        return;
      }
      const map = new Map();
      for (const sym of json.symbols) {
        if (!sym || !sym.key) {
          continue;
        }
        const entry = { asset_uri: null, frames: null, period_ticks: null };
        if (sym.web) {
          if (sym.web.asset_uri) {
            entry.asset_uri = sym.web.asset_uri;
          }
          if (Array.isArray(sym.web.frames)) {
            entry.frames = sym.web.frames;
            entry.period_ticks = sym.web.period_ticks || 1;
          }
        }
        map.set(sym.key, entry);
      }
      state.skin = map;
    } catch (_) {
      // ignore
    }
  }

  async function loadOverlayConfig() {
    try {
      const res = await fetch("overlay.detjson");
      if (!res.ok) {
        return;
      }
      const json = await res.json();
      if (!json) {
        return;
      }
      state.overlay.grid = !!json.grid;
      state.overlay.bounds = !!json.bounds;
      state.overlay.delta = !!json.delta;
    } catch (_) {
      // ignore
    }
  }

  function syncOverlayToggles() {
    ovGrid.checked = state.overlay.grid;
    ovBounds.checked = state.overlay.bounds;
    ovDelta.checked = state.overlay.delta;
  }

  function updateOverlayFromToggles() {
    state.overlay.grid = ovGrid.checked;
    state.overlay.bounds = ovBounds.checked;
    state.overlay.delta = ovDelta.checked;
  }

  function setControlsEnabled(enabled) {
    btnPlay.disabled = !enabled;
    btnStepBack.disabled = !enabled;
    btnStepForward.disabled = !enabled;
    seek.disabled = !enabled;
  }

  function sendInputEvent(code, kind) {
    if (!inputEndpoint || !state.live) {
      return;
    }
    const url = `${inputEndpoint}?code=${encodeURIComponent(code)}&kind=${encodeURIComponent(kind)}`;
    fetch(url, { method: "GET", mode: "cors", cache: "no-store" }).catch(() => {});
  }

  function clearInput() {
    if (!inputEndpoint || !state.live) {
      return;
    }
    const url = `${inputEndpoint}?kind=clear`;
    fetch(url, { method: "GET", mode: "cors", cache: "no-store" }).catch(() => {});
  }

  function handleKeyDown(ev) {
    if (!inputEndpoint || !state.live) {
      return;
    }
    const code = ev.code;
    if (!inputKeys.has(code)) {
      return;
    }
    if (ev.repeat) {
      ev.preventDefault();
      return;
    }
    sendInputEvent(code, "down");
    ev.preventDefault();
  }

  function handleKeyUp(ev) {
    if (!inputEndpoint || !state.live) {
      return;
    }
    const code = ev.code;
    if (!inputKeys.has(code)) {
      return;
    }
    sendInputEvent(code, "up");
    ev.preventDefault();
  }

  function setupInputCapture() {
    if (!inputEndpoint || !state.live) {
      return;
    }
    window.addEventListener("keydown", handleKeyDown, { passive: false });
    window.addEventListener("keyup", handleKeyUp, { passive: false });
    window.addEventListener("blur", clearInput);
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) {
        clearInput();
      }
    });
  }

  async function fetchManifest(noCache) {
    try {
      const stamp = noCache ? `?t=${Date.now()}` : "";
      const res = await fetch(`../manifest.detjson${stamp}`, { cache: "no-store" });
      if (!res.ok) {
        return null;
      }
      return await res.json();
    } catch (_) {
      return null;
    }
  }

  async function refreshManifest() {
    const json = await fetchManifest(true);
    if (!json) {
      status.textContent = "waiting...";
      return;
    }
    state.manifest = json;
    state.frames = json.frames || [];
    if (state.frames.length === 0) {
      status.textContent = "waiting...";
      return;
    }
    seek.max = String(Math.max(0, state.frames.length - 1));
    const latest = state.frames.length - 1;
    await loadFrame(latest);
  }

  function commandKey(cmd) {
    return JSON.stringify(cmd);
  }

  function commandBounds(cmd, width, height, includeClear) {
    if (!cmd) {
      return null;
    }
    switch (cmd.kind) {
      case "Clear":
        return includeClear ? { x: 0, y: 0, w: width, h: height } : null;
      case "RectFill":
      case "RectStroke":
      case "Sprite": {
        const w = applyAa(cmd, cmd.w);
        const h = applyAa(cmd, cmd.h);
        if (w <= 0 || h <= 0) {
          return null;
        }
        return { x: applyAa(cmd, cmd.x), y: applyAa(cmd, cmd.y), w, h };
      }
      case "Line": {
        const thickness = Math.max(1, applyAa(cmd, cmd.thickness ?? 1));
        const x1 = applyAa(cmd, cmd.x1);
        const y1 = applyAa(cmd, cmd.y1);
        const x2 = applyAa(cmd, cmd.x2);
        const y2 = applyAa(cmd, cmd.y2);
        const minX = Math.min(x1, x2) - thickness / 2;
        const minY = Math.min(y1, y2) - thickness / 2;
        const maxX = Math.max(x1, x2) + thickness / 2;
        const maxY = Math.max(y1, y2) + thickness / 2;
        return { x: minX, y: minY, w: maxX - minX, h: maxY - minY };
      }
      case "CircleFill":
      case "CircleStroke":
      case "ArcStroke": {
        const r = applyAa(cmd, cmd.r);
        if (r <= 0) {
          return null;
        }
        const thickness = Math.max(1, applyAa(cmd, cmd.thickness ?? 1));
        const pad = cmd.kind === "CircleFill" ? 0 : thickness / 2;
        const x = applyAa(cmd, cmd.cx) - r - pad;
        const y = applyAa(cmd, cmd.cy) - r - pad;
        const size = r * 2 + pad * 2;
        return { x, y, w: size, h: size };
      }
      case "CurveCubicStroke": {
        const thickness = Math.max(1, applyAa(cmd, cmd.thickness ?? 1));
        const xs = [cmd.p0x, cmd.p1x, cmd.p2x, cmd.p3x].map((v) => applyAa(cmd, v));
        const ys = [cmd.p0y, cmd.p1y, cmd.p2y, cmd.p3y].map((v) => applyAa(cmd, v));
        const minX = Math.min(...xs) - thickness / 2;
        const minY = Math.min(...ys) - thickness / 2;
        const maxX = Math.max(...xs) + thickness / 2;
        const maxY = Math.max(...ys) + thickness / 2;
        return { x: minX, y: minY, w: maxX - minX, h: maxY - minY };
      }
      case "Text": {
        const size = applyAa(cmd, cmd.size ?? cmd.size_px ?? 12);
        const text = cmd.text || "";
        const w = Math.ceil(text.length * size * 0.6);
        return { x: applyAa(cmd, cmd.x), y: applyAa(cmd, cmd.y), w, h: size };
      }
      default:
        return null;
    }
  }

  function mergeBounds(base, next) {
    if (!next) {
      return base;
    }
    if (!base) {
      return { x: next.x, y: next.y, w: next.w, h: next.h };
    }
    const minX = Math.min(base.x, next.x);
    const minY = Math.min(base.y, next.y);
    const maxX = Math.max(base.x + base.w, next.x + next.w);
    const maxY = Math.max(base.y + base.h, next.y + next.h);
    return { x: minX, y: minY, w: maxX - minX, h: maxY - minY };
  }

  function computeBounds(cmds, width, height) {
    let bounds = null;
    for (const cmd of cmds) {
      bounds = mergeBounds(bounds, commandBounds(cmd, width, height, false));
    }
    return bounds;
  }

  function computeGridSize(cmds) {
    const counts = new Map();
    for (const cmd of cmds) {
      if (cmd.kind !== "RectFill" && cmd.kind !== "RectStroke" && cmd.kind !== "Sprite") {
        continue;
      }
      const w = applyAa(cmd, cmd.w);
      const h = applyAa(cmd, cmd.h);
      if (w <= 0 || h <= 0) {
        continue;
      }
      const key = `${w}x${h}`;
      counts.set(key, (counts.get(key) || 0) + 1);
    }
    let best = null;
    for (const [key, count] of counts.entries()) {
      const [w, h] = key.split("x").map((v) => Number(v));
      const area = w * h;
      if (!best || count > best.count || (count === best.count && area < best.area)) {
        best = { w, h, count, area };
      }
    }
    return best ? { w: best.w, h: best.h } : null;
  }

  function drawGrid(frame) {
    const size = computeGridSize(frame.cmds);
    if (!size) {
      return;
    }
    ctx.save();
    ctx.strokeStyle = "rgba(255,255,255,0.12)";
    ctx.lineWidth = 1;
    for (let x = 0; x <= frame.width; x += size.w) {
      ctx.beginPath();
      ctx.moveTo(x + 0.5, 0);
      ctx.lineTo(x + 0.5, frame.height);
      ctx.stroke();
    }
    for (let y = 0; y <= frame.height; y += size.h) {
      ctx.beginPath();
      ctx.moveTo(0, y + 0.5);
      ctx.lineTo(frame.width, y + 0.5);
      ctx.stroke();
    }
    ctx.restore();
  }

  function drawBounds(frame) {
    const bounds = computeBounds(frame.cmds, frame.width, frame.height);
    if (!bounds) {
      return;
    }
    ctx.save();
    ctx.strokeStyle = "rgba(0,200,255,0.7)";
    ctx.lineWidth = 1;
    ctx.strokeRect(bounds.x, bounds.y, bounds.w, bounds.h);
    ctx.restore();
  }

  function drawDelta(curr, prev) {
    if (!prev) {
      return;
    }
    const max = Math.max(curr.cmds.length, prev.cmds.length);
    let bounds = null;
    for (let i = 0; i < max; i += 1) {
      const a = curr.cmds[i];
      const b = prev.cmds[i];
      if (!a || !b || commandKey(a) !== commandKey(b)) {
        const box = commandBounds(a || b, curr.width, curr.height, true);
        bounds = mergeBounds(bounds, box);
      }
    }
    if (!bounds) {
      return;
    }
    ctx.save();
    ctx.fillStyle = "rgba(255,200,0,0.25)";
    ctx.fillRect(bounds.x, bounds.y, bounds.w, bounds.h);
    ctx.restore();
  }

  function drawOverlay(curr, prev) {
    if (state.overlay.grid) {
      drawGrid(curr);
    }
    if (state.overlay.bounds) {
      drawBounds(curr);
    }
    if (state.overlay.delta) {
      drawDelta(curr, prev);
    }
  }

  async function init() {
    await loadSkin();
    await loadOverlayConfig();
    syncOverlayToggles();
    if (state.live) {
      setControlsEnabled(false);
      await refreshManifest();
      state.liveTimer = setInterval(refreshManifest, 300);
    } else {
      const json = await fetchManifest(false);
      if (!json) {
        throw new Error("manifest not found");
      }
      state.manifest = json;
      state.frames = json.frames || [];
      seek.max = String(Math.max(0, state.frames.length - 1));
      seek.value = "0";
      state.current = 0;
      setControlsEnabled(true);
      await loadFrame(0);
    }

    btnPlay.addEventListener("click", () => {
      if (state.live) {
        return;
      }
      setPlaying(!state.playing);
    });
    btnStepBack.addEventListener("click", () => {
      if (state.live) {
        return;
      }
      step(-1);
    });
    btnStepForward.addEventListener("click", () => {
      if (state.live) {
        return;
      }
      step(1);
    });
    seek.addEventListener("input", async (ev) => {
      if (state.live) {
        return;
      }
      const value = Number(ev.target.value || 0);
      await loadFrame(value);
    });
    ovGrid.addEventListener("change", async () => {
      updateOverlayFromToggles();
      await renderCurrent();
    });
    ovBounds.addEventListener("change", async () => {
      updateOverlayFromToggles();
      await renderCurrent();
    });
    ovDelta.addEventListener("change", async () => {
      updateOverlayFromToggles();
      await renderCurrent();
    });
    setupInputCapture();
  }

  init().catch((err) => {
    console.error(err);
    status.textContent = "failed to load";
  });
})();
"#
        .to_string()
}

fn copy_skin_assets(out_dir: &Path, skin_path: &Path, text: &str) -> Result<(), String> {
    use std::path::Component;

    let json: Value = serde_json::from_str(text).map_err(|error| format!("E_BOGAE_SKIN_JSON {error}"))?;
    let symbols = json.get("symbols").and_then(Value::as_array)
        .filter(|_| json.get("kind").and_then(Value::as_str) == Some("bogae_skin_manifest_v1"))
        .ok_or("E_BOGAE_SKIN_SCHEMA")?;
    let base = skin_path.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let base = base.canonicalize().map_err(|error| format!("E_BOGAE_SKIN_READ {error}"))?;
    let mut copied = std::collections::BTreeSet::new();
    for symbol in symbols {
        let Some(web) = symbol.get("web") else { continue; };
        let frames = web.get("frames").map(|value| value.as_array().ok_or("E_BOGAE_SKIN_SCHEMA")).transpose()?;
        for value in web.get("asset_uri").into_iter().chain(frames.into_iter().flatten()) {
            let uri = value.as_str().ok_or("E_BOGAE_SKIN_SCHEMA")?;
            let relative = Path::new(uri);
            if relative.as_os_str().is_empty() || uri.contains(['\\', ':', '?', '#', '%'])
                || !relative.components().all(|component| matches!(component, Component::Normal(_)))
            {
                return Err(format!("E_BOGAE_SKIN_ASSET_PATH {uri}"));
            }
            if !copied.insert(relative) {
                continue;
            }
            let asset = base.join(relative).canonicalize()
                .map_err(|error| format!("E_BOGAE_SKIN_ASSET_READ {uri} {error}"))?;
            if !asset.starts_with(&base) || !asset.is_file() {
                return Err(format!("E_BOGAE_SKIN_ASSET_PATH {uri}"));
            }
            let target = out_dir.join(relative);
            fs::create_dir_all(target.parent().ok_or("E_BOGAE_SKIN_ASSET_PATH")?)
                .map_err(|error| format!("E_BOGAE_SKIN_ASSET_WRITE {uri} {error}"))?;
            let mut target = fs::OpenOptions::new().create_new(true).write(true).open(target)
                .map_err(|error| format!("E_BOGAE_SKIN_ASSET_WRITE {uri} {error}"))?;
            std::io::copy(&mut fs::File::open(asset).map_err(|error| format!("E_BOGAE_SKIN_ASSET_READ {uri} {error}"))?, &mut target)
                .map_err(|error| format!("E_BOGAE_SKIN_ASSET_WRITE {uri} {error}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_grid_game_bogae_web_playback_viewer_assets_expose_controls() {
        let index_html = build_index_html(false);
        let live_html = build_index_html(true);
        let viewer_js = build_viewer_js();
        let manifest = build_manifest_text(
            0,
            4,
            &[PlaybackFrameMeta {
                madi: 0,
                state_hash: "blake3:state".to_string(),
                hash: "blake3:bogae".to_string(),
                cmd_count: 65,
                file: "frames/000000.bdl1.detbin".to_string(),
            }],
            "BDL1",
        );

        for required in [
            "btn-play",
            "btn-step-back",
            "btn-step-forward",
            "seek",
            "ov-grid",
            "ov-bounds",
            "ov-delta",
            "status",
        ] {
            assert!(
                index_html.contains(required),
                "index.html missing {required}"
            );
            assert!(live_html.contains(required), "live.html missing {required}");
            assert!(viewer_js.contains(required), "viewer.js missing {required}");
        }

        assert!(index_html.contains("Bogae Playback Viewer"));
        assert!(live_html.contains("Bogae Live Viewer"));
        assert!(live_html.contains("data-live=\"1\""));
        assert!(viewer_js.contains("../manifest.detjson"));
        assert!(viewer_js.contains("frameMeta.file"));
        assert!(viewer_js.contains("setupInputCapture"));
        assert!(manifest.contains("\"kind\": \"bogae_web_playback_v1\""));
        assert!(manifest.contains("\"codec\": \"BDL1\""));
        assert!(manifest.contains("\"file\": \"frames/000000.bdl1.detbin\""));
    }

    #[test]
    fn std_grid_game_bogae_viewer_js_dom_input_and_playback_markers_exist() {
        let viewer_js = build_viewer_js();
        for required in [
            "function handleKeyDown",
            "function handleKeyUp",
            "function clearInput",
            "window.addEventListener(\"blur\", clearInput)",
            "document.addEventListener(\"visibilitychange\"",
            "if (ev.repeat)",
            "sendInputEvent(code, \"down\")",
            "sendInputEvent(code, \"up\")",
            "fetch(`../manifest.detjson${stamp}`",
            "await loadFrame(latest)",
            "step(-1)",
            "step(1)",
            "updateOverlayFromToggles",
        ] {
            assert!(viewer_js.contains(required), "viewer.js missing {required}");
        }
    }

    #[test]
    fn std_grid_game_bogae_browser_dom_viewer_asset_markers_exist() {
        let index_html = build_index_html(false);
        let live_html = build_index_html(true);
        let viewer_js = build_viewer_js();

        for required in [
            "<canvas id=\"canvas\"></canvas>",
            "btn-play",
            "btn-step-back",
            "btn-step-forward",
            "seek",
            "ov-grid",
            "ov-bounds",
            "ov-delta",
            "status",
        ] {
            assert!(
                index_html.contains(required),
                "index.html missing {required}"
            );
            assert!(live_html.contains(required), "live.html missing {required}");
        }

        assert!(index_html.contains("Bogae Playback Viewer"));
        assert!(live_html.contains("Bogae Live Viewer"));
        assert!(live_html.contains("data-live=\"1\""));
        for required in [
            "const canvas = document.getElementById(\"canvas\")",
            "const ctx = canvas.getContext(\"2d\")",
            "fetch(`../manifest.detjson${stamp}`",
            "await loadFrame(0)",
            "await loadFrame(latest)",
            "btnStepForward.addEventListener(\"click\"",
            "seek.addEventListener(\"input\"",
            "ovGrid.addEventListener(\"change\"",
            "setControlsEnabled(false)",
            "setControlsEnabled(true)",
        ] {
            assert!(viewer_js.contains(required), "viewer.js missing {required}");
        }
    }

    #[test]
    fn std_grid_game_bogae_browser_input_delivery_viewer_markers_exist() {
        let live_html = build_index_html(true);
        let viewer_js = build_viewer_js();

        assert!(live_html.contains("data-live=\"1\""));
        for required in [
            "params.get(\"input\")",
            "state.live = isLive",
            "function sendInputEvent",
            "function clearInput",
            "encodeURIComponent(code)",
            "encodeURIComponent(kind)",
            "if (ev.repeat)",
            "window.addEventListener(\"keydown\", handleKeyDown",
            "window.addEventListener(\"keyup\", handleKeyUp",
            "window.addEventListener(\"blur\", clearInput)",
            "document.addEventListener(\"visibilitychange\"",
            "clearInput();",
        ] {
            assert!(viewer_js.contains(required), "viewer.js missing {required}");
        }
    }
}
