use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value as JsonValue;

use crate::artifact_output::write_text_artifact_atomic;
use crate::geoul_bundle::{audit_hash, GeoulBundleReader};
use crate::state_trace_wire::escape_json_string_contents as escape_json;

#[cfg(feature = "internal-tools")]
#[doc(hidden)]
pub use crate::replay_admission::SealedGeoulBundleReader;


pub fn run_geoul_hash(dir: &Path) -> Result<(), String> {
    let hash = audit_hash(&dir.join("audit.ddni"))?;
    println!("audit_hash={}", hash);
    Ok(())
}

#[cfg(feature = "internal-tools")]
pub(crate) fn run_sealed_geoul_hash(dir: &Path) -> Result<(), String> {
    let hash = crate::replay_admission::sealed_geoul_audit_hash(dir)?;
    println!("audit_hash={hash}");
    Ok(())
}

pub fn run_geoul_seek(dir: &Path, madi: u64) -> Result<(), String> {
    print_geoul_state_hash(GeoulBundleReader::open(dir)?, madi)
}

#[cfg(feature = "internal-tools")]
pub(crate) fn run_sealed_geoul_seek(dir: &Path, madi: u64) -> Result<(), String> {
    print_geoul_state_hash(crate::replay_admission::open_sealed_geoul(dir)?, madi)
}

fn print_geoul_state_hash(mut reader: GeoulBundleReader, madi: u64) -> Result<(), String> {
    let frame = reader.read_frame_header(madi)?;
    println!("state_hash=blake3:{}", hex32(&frame.state_hash));
    Ok(())
}

fn hex32(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}
#[derive(Deserialize)]
struct GeoulRecordMakeSpec<M> {
    schema: Option<String>,
    meta: M,
    steps: Vec<GeoulRecordStepSpec>,
}

#[derive(Deserialize)]
struct GeoulRecordMeta {
    ssot_version: String,
    created_at: String,
    cmd: String,
}

#[derive(Deserialize)]
struct GeoulRecordStepSpec {
    step: u64,
    state_hash: String,
    inputs_ref: Option<String>,
}

struct GeoulRecordStep {
    step: u64,
    state_hash: String,
}

fn read_record_make_spec<M: serde::de::DeserializeOwned>(input: &Path) -> Result<GeoulRecordMakeSpec<M>, String> {
    let text = fs::read_to_string(input)
        .map_err(|e| format!("E_GEOUL_RECORD_READ {} {}", input.display(), e))?;
    let spec: GeoulRecordMakeSpec<M> =
        serde_json::from_str(&text).map_err(|e| format!("E_GEOUL_RECORD_PARSE {}", e))?;
    if let Some(schema) = spec.schema.as_deref() {
        if schema != "geoul.record.make.v0" {
            return Err(format!("E_GEOUL_RECORD_SCHEMA {}", schema));
        }
    }
    Ok(spec)
}

pub fn run_geoul_record_make(input: &Path, out: Option<&Path>) -> Result<(), String> {
    let spec = read_record_make_spec(input)?;
    let header = build_record_header_line(&spec.meta);
    let mut lines = Vec::with_capacity(spec.steps.len() + 1);
    lines.push(header);
    for step in &spec.steps {
        lines.push(build_record_step_line(step));
    }
    let mut output = String::new();
    for (idx, line) in lines.iter().enumerate() {
        if idx > 0 {
            output.push('\n');
        }
        output.push_str(line);
    }
    output.push('\n');
    if let Some(out_path) = out {
        write_text_artifact_atomic(out_path, &output)?;
    } else {
        print!("{}", output);
    }
    Ok(())
}

pub fn run_geoul_record_check(input: &Path) -> Result<(), String> {
    let text = fs::read_to_string(input)
        .map_err(|e| format!("E_GEOUL_RECORD_READ {} {}", input.display(), e))?;
    let steps = parse_geoul_record(input, &text, |_| Ok(()))?;
    print_geoul_record(&steps, None);
    Ok(())
}

#[cfg(feature = "internal-tools")]
pub(crate) fn run_sealed_geoul_record_check(input: &Path) -> Result<(), String> {
    use crate::ssot_lineage::{validate_stored_product_lineage, StoredProductSsotLineage};
    use sha2::{Digest, Sha256};

    let text = fs::read_to_string(input)
        .map_err(|e| format!("E_GEOUL_RECORD_READ {} {}", input.display(), e))?;
    if !text.ends_with('\n') {
        return Err(format!(
            "E_GEOUL_RECORD_SEAL_MISSING {} 마지막 seal 행과 LF가 필요합니다",
            input.display()
        ));
    }
    let without_final_lf = &text[..text.len() - 1];
    let footer_start = without_final_lf.rfind('\n').map(|idx| idx + 1).unwrap_or(0);
    let content = &text.as_bytes()[..footer_start];
    let footer_line = without_final_lf[footer_start..].trim_end_matches('\r');
    let footer: JsonValue = serde_json::from_str(footer_line)
        .map_err(|e| format!("E_GEOUL_RECORD_SEAL_PARSE {} {}", input.display(), e))?;
    if footer.get("kind").and_then(|value| value.as_str()) != Some("seal") {
        return Err(format!(
            "E_GEOUL_RECORD_SEAL_MISSING {} 마지막 행이 seal이 아닙니다",
            input.display()
        ));
    }
    let expected_record_sha256 = footer
        .get("record_sha256")
        .and_then(|value| value.as_str())
        .ok_or_else(|| {
            format!(
                "E_GEOUL_RECORD_SEAL_MISSING {} record_sha256가 없습니다",
                input.display()
            )
        })?;
    let actual_record_sha256 = format!("sha256:{:x}", Sha256::digest(content));
    if expected_record_sha256 != actual_record_sha256 {
        return Err(format!(
            "E_GEOUL_RECORD_SEAL_MISMATCH {} 기록={} 계산={}",
            input.display(),
            expected_record_sha256,
            actual_record_sha256
        ));
    }
    let content_text = std::str::from_utf8(content)
        .map_err(|e| format!("E_GEOUL_RECORD_UTF8 {} {}", input.display(), e))?;
    let steps = parse_geoul_record(input, content_text, |meta| {
        let lineage = StoredProductSsotLineage {
            ssot_version: meta
                .get("ssot_version")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string(),
            ssot_bundle_hash: meta
                .get("ssot_bundle_hash")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string(),
            toolchain_version: meta
                .get("toolchain_version")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string(),
            project_ssot_pin_status: meta
                .get("project_ssot_pin_status")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string(),
        };
        validate_stored_product_lineage(&lineage)

    })?;
    print_geoul_record(&steps, Some(&actual_record_sha256));
    Ok(())
}

fn parse_geoul_record(
    input: &Path,
    text: &str,
    validate_metadata: impl FnOnce(&serde_json::Map<String, JsonValue>) -> Result<(), String>,
) -> Result<Vec<GeoulRecordStep>, String> {
    let mut lines = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        lines.push((idx + 1, trimmed.to_string()));
    }
    if lines.is_empty() {
        return Err("E_GEOUL_RECORD_EMPTY geoul.record.v0 파일이 비었습니다".to_string());
    }
    let (header_line_no, header_line) = lines[0].clone();
    let header_value: JsonValue = serde_json::from_str(&header_line).map_err(|e| {
        format!(
            "E_GEOUL_RECORD_HEADER_PARSE {}:{} {}",
            input.display(),
            header_line_no,
            e
        )
    })?;
    let schema = header_value
        .get("schema")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            format!(
                "E_GEOUL_RECORD_HEADER {}:{} schema 누락",
                input.display(),
                header_line_no
            )
        })?;
    if schema != "geoul.record.v0" {
        return Err(format!(
            "E_GEOUL_RECORD_SCHEMA {}:{} {}",
            input.display(),
            header_line_no,
            schema
        ));
    }
    let meta = header_value
        .get("meta")
        .and_then(|v| v.as_object())
        .ok_or_else(|| {
            format!(
                "E_GEOUL_RECORD_HEADER {}:{} meta 누락",
                input.display(),
                header_line_no
            )
        })?;
    for key in ["ssot_version", "created_at", "cmd"] {
        let ok = meta.get(key).and_then(|v| v.as_str()).is_some();
        if !ok {
            return Err(format!(
                "E_GEOUL_RECORD_HEADER {}:{} meta.{} 누락",
                input.display(),
                header_line_no,
                key
            ));
        }
    }

    validate_metadata(meta)?;

    let mut steps = Vec::new();
    for (line_no, line) in lines.iter().skip(1) {
        let value: JsonValue = serde_json::from_str(line).map_err(|e| {
            format!(
                "E_GEOUL_RECORD_STEP_PARSE {}:{} {}",
                input.display(),
                line_no,
                e
            )
        })?;
        let kind = value.get("kind").and_then(|v| v.as_str()).ok_or_else(|| {
            format!(
                "E_GEOUL_RECORD_STEP {}:{} kind 누락",
                input.display(),
                line_no
            )
        })?;
        if kind != "step" {
            return Err(format!(
                "E_GEOUL_RECORD_STEP_KIND {}:{} {}",
                input.display(),
                line_no,
                kind
            ));
        }
        let step = value.get("step").and_then(|v| v.as_u64()).ok_or_else(|| {
            format!(
                "E_GEOUL_RECORD_STEP {}:{} step 누락",
                input.display(),
                line_no
            )
        })?;
        let state_hash = value
            .get("state_hash")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                format!(
                    "E_GEOUL_RECORD_STEP {}:{} state_hash 누락",
                    input.display(),
                    line_no
                )
            })?
            .to_string();
        let inputs_ref = value
            .get("inputs_ref")
            .map(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or(None);
        if value.get("inputs_ref").is_some() && inputs_ref.is_none() {
            return Err(format!(
                "E_GEOUL_RECORD_STEP {}:{} inputs_ref 형식 오류",
                input.display(),
                line_no
            ));
        }
        steps.push(GeoulRecordStep { step, state_hash });
    }

    Ok(steps)
}

fn print_geoul_record(steps: &[GeoulRecordStep], seal: Option<&str>) {
    println!("schema=geoul.record.v0");
    if let Some(seal) = seal {
        println!("record_sha256={seal}");
    }
    println!("step_count={}", steps.len());
    if let (Some(first), Some(last)) = (steps.first(), steps.last()) {
        println!("first_step={}", first.step);
        println!("last_step={}", last.step);
        println!("first_state_hash={}", first.state_hash);
        println!("last_state_hash={}", last.state_hash);
    }
}

fn build_record_header_line(meta: &GeoulRecordMeta) -> String {
    let mut out = String::new();
    out.push_str("{\"schema\":\"geoul.record.v0\",\"meta\":{");
    out.push_str("\"ssot_version\":\"");
    out.push_str(&escape_json(&meta.ssot_version));
    out.push_str("\",\"created_at\":\"");
    out.push_str(&escape_json(&meta.created_at));
    out.push_str("\",\"cmd\":\"");
    out.push_str(&escape_json(&meta.cmd));
    out.push_str("\"}}");
    out
}

fn build_record_step_line(step: &GeoulRecordStepSpec) -> String {
    let mut out = String::new();
    out.push_str("{\"kind\":\"step\",\"step\":");
    out.push_str(&step.step.to_string());
    out.push_str(",\"state_hash\":\"");
    out.push_str(&escape_json(&step.state_hash));
    out.push_str("\"");
    if let Some(inputs_ref) = step.inputs_ref.as_deref() {
        out.push_str(",\"inputs_ref\":\"");
        out.push_str(&escape_json(inputs_ref));
        out.push('"');
    }
    out.push('}');
    out
}

#[cfg(feature = "internal-tools")]
pub(crate) fn sealed_run_record(
    lineage: &crate::ssot_lineage::StoredProductSsotLineage,
    command: &str,
    steps: &[(u64, String)],
) -> Result<String, String> {
    use time::OffsetDateTime;
    let now = OffsetDateTime::now_utc();
    let created_at = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:09}Z",
        now.year(), u8::from(now.month()), now.day(), now.hour(), now.minute(), now.second(), now.nanosecond());
    encode_sealed_record(lineage, &created_at, command,
        steps.iter().map(|(madi, hash)| (*madi, hash.as_str(), None)))
}

#[cfg(feature = "internal-tools")]
#[derive(Deserialize)]
struct SealedRecordSpecMeta {
    ssot_version: String,
    #[serde(default)]
    ssot_bundle_hash: String,
    #[serde(default)]
    toolchain_version: String,
    #[serde(default)]
    project_ssot_pin_status: String,
    created_at: String,
    cmd: String,
}

#[cfg(feature = "internal-tools")]
pub(crate) fn run_sealed_geoul_record_make(input: &Path, out: Option<&Path>) -> Result<(), String> {
    let spec: GeoulRecordMakeSpec<SealedRecordSpecMeta> = read_record_make_spec(input)?;
    let meta = spec.meta;
    let lineage = crate::ssot_lineage::StoredProductSsotLineage {
        ssot_version: meta.ssot_version,
        ssot_bundle_hash: meta.ssot_bundle_hash,
        toolchain_version: meta.toolchain_version,
        project_ssot_pin_status: meta.project_ssot_pin_status,
    };
    let text = encode_sealed_record(&lineage, &meta.created_at, &meta.cmd,
        spec.steps.iter().map(|step| (step.step, step.state_hash.as_str(), step.inputs_ref.as_deref())))?;
    if let Some(target) = out {
        if crate::artifact_output::existing_input_output_alias(input, target) {
            return Err(format!("E_GEOUL_RECORD_OUTPUT_ALIAS {}", target.display()));
        }
        write_text_artifact_atomic(target, &text)?;
    } else {
        print!("{text}");
    }
    Ok(())
}

#[cfg(feature = "internal-tools")]
fn encode_sealed_record<'a>(
    lineage: &crate::ssot_lineage::StoredProductSsotLineage,
    created_at: &str,
    command: &str,
    steps: impl IntoIterator<Item = (u64, &'a str, Option<&'a str>)>,
) -> Result<String, String> {
    use serde::Serialize;
    use sha2::{Digest, Sha256};

    #[derive(Serialize)]
    struct Meta<'a> {
        #[serde(flatten)]
        lineage: &'a crate::ssot_lineage::StoredProductSsotLineage,
        created_at: &'a str,
        cmd: &'a str,
    }
    #[derive(Serialize)]
    struct Header<'a> {
        schema: &'static str,
        meta: Meta<'a>,
    }
    #[derive(Serialize)]
    struct Step<'a> {
        kind: &'static str,
        step: u64,
        state_hash: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        inputs_ref: Option<&'a str>,
    }

    crate::ssot_lineage::validate_stored_product_lineage(lineage)?;
    let header = Header { schema: "geoul.record.v0", meta: Meta { lineage, created_at, cmd: command } };
    let encode_error = |err| format!("E_GEOUL_RECORD_JSON {err}");
    let mut body = serde_json::to_string(&header).map_err(encode_error)?;
    body.push('\n');
    for (madi, state_hash, inputs_ref) in steps {
        let row = Step { kind: "step", step: madi, state_hash, inputs_ref };
        body.push_str(&serde_json::to_string(&row).map_err(encode_error)?);
        body.push('\n');
    }
    let seal = Sha256::digest(body.as_bytes());
    body.push_str(&format!("{{\"kind\":\"seal\",\"record_sha256\":\"sha256:{seal:x}\"}}\n"));
    Ok(body)
}

#[cfg(feature = "internal-tools")]
#[doc(hidden)]
pub struct RunManifest<'a> {
    pub entry: &'a str,
    pub seed: u64,
    pub ticks: u64,
    pub state_hash: &'a str,
    pub trace_hash: &'a str,
    pub bogae_hash: Option<&'a str>,
    pub lineage: &'a crate::ssot_lineage::StoredProductSsotLineage,
    pub age_source: &'a str,
    pub age_target: ddonirang_lang::AgeTarget,
    pub contract: &'a str,
    pub detmath_seal_hash: &'a str,
    pub nuri_lock_hash: &'a str,
}

#[cfg(feature = "internal-tools")]
#[doc(hidden)]
pub fn encode_run_manifest<'a>(
    input: RunManifest<'a>,
    artifact_pins: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<String, String> {
    use serde_json::json;
    use sha2::{Digest, Sha256};

    let mut pins: Vec<_> = artifact_pins.into_iter().collect();
    pins.sort_unstable();
    let pins: Vec<_> = pins
        .into_iter()
        .map(|(id, hash)| json!({ "id": id, "hash": hash }))
        .collect();
    let mut manifest = json!({
        "kind": "run_manifest_v1",
        "entry": input.entry,
        "seed": crate::input_receipt::exact_u64_text(input.seed),
        "ticks": input.ticks,
        "ssot_version": input.lineage.ssot_version,
        "ssot_bundle_hash": input.lineage.ssot_bundle_hash,
        "toolchain_version": input.lineage.toolchain_version,
        "project_ssot_pin_status": input.lineage.project_ssot_pin_status,
        "state_hash": input.state_hash,
        "trace_hash": input.trace_hash,
        "bogae_hash": input.bogae_hash,
        "artifact_pins": pins,
        "age_target_source": input.age_source,
        "age_target_value": input.age_target.label(),
        "contract": input.contract,
        "detmath_seal_hash": input.detmath_seal_hash,
        "nuri_lock_hash": input.nuri_lock_hash,
        "manifest_sha256": "",
    });
    let unsigned = serde_json::to_vec(&manifest).map_err(|err| format!("E_RUN_MANIFEST_SEAL_JSON {err}"))?;
    manifest["manifest_sha256"] = json!(format!("sha256:{:x}", Sha256::digest(&unsigned)));
    let text = serde_json::to_string_pretty(&manifest).map_err(|err| format!("E_RUN_MANIFEST_JSON {err}"))?;
    Ok(text + "\n")
}

#[cfg(feature = "internal-tools")]
pub(crate) fn sealed_run_manifest(
    entry: &str, seed: u64, ticks: u64, state_hash: &str, trace_hash: &str,
    lineage: &crate::ssot_lineage::StoredProductSsotLineage,
    age: (&str, ddonirang_lang::AgeTarget), seals: &(String, String),
    bogae_hash: Option<&str>,
) -> Result<String, String> {
    crate::ssot_lineage::validate_stored_product_lineage(lineage)?;
    encode_run_manifest(
        RunManifest {
            entry,
            seed,
            ticks,
            state_hash,
            trace_hash,
            bogae_hash,
            lineage,
            age_source: age.0,
            age_target: age.1,
            contract: "D-STRICT",
            detmath_seal_hash: &seals.0,
            nuri_lock_hash: &seals.1,
        },
        [],
    )
}
