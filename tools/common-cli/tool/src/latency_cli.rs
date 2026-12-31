use std::path::Path;
use crate::geoul_bundle::TraceTier;
use crate::ssot_lineage::{ProductSsotLineage, ProjectSsotPin, StoredProductSsotLineage};
use ddonirang_lang::AgeTarget;

use ddonirang_core::seulgi::latency::{
    build_replay_header, simulate, LatencyEvent, LatencyMode, LatencyPolicy, LatencySchedule,
    ScheduledPacket,
};

use crate::detjson::{sha256_hex, write_text};

pub fn run_simulate(
    l_madi: u64,
    mode: LatencyMode,
    count: u64,
    seed: u64,
    current_madi: u64,
    out: Option<&Path>,
) -> Result<(), String> {
    let policy = LatencyPolicy { l_madi, mode, seed };
    let events = simulate(policy, count);
    let detjson = build_detjson(policy, &events, current_madi);
    let hash = sha256_hex(detjson.as_bytes());
    if let Some(path) = out {
        write_text(path, &detjson)?;
    } else {
        println!("{}", detjson);
    }
    println!("latency_hash=sha256:{}", hash);
    Ok(())
}

fn build_detjson(policy: LatencyPolicy, events: &[LatencyEvent], current_madi: u64) -> String {
    let mode = match policy.mode {
        LatencyMode::Fixed => "fixed",
        LatencyMode::Jitter => "jitter",
    };
    let replay_header = build_replay_header(policy.l_madi);
    let mut out = String::new();
    out.push_str("{\"schema\":\"latency.simulation.v1\",\"L\":");
    out.push_str(&policy.l_madi.to_string());
    out.push_str(",\"mode\":\"");
    out.push_str(mode);
    out.push_str("\",\"seed\":");
    out.push_str(&policy.seed.to_string());
    out.push_str(",\"current_madi\":");
    out.push_str(&current_madi.to_string());
    out.push_str(",\"replay_header\":{\"seulgi_latency_madi\":");
    out.push_str(&replay_header.seulgi_latency_madi.to_string());
    out.push_str(",\"seulgi_latency_drop_policy\":\"");
    out.push_str(&replay_header.seulgi_latency_drop_policy);
    out.push_str("\"");
    out.push_str(",\"created_at\":\"");
    out.push_str(&replay_header.created_at);
    out.push_str("\"}");
    out.push_str(",\"schedule\":[");
    for (idx, ev) in events.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let schedule = LatencySchedule::new(ev.deliver_madi.saturating_sub(ev.madi), ev.madi);
        let packet = ScheduledPacket::from_schedule(schedule, current_madi);
        out.push_str("{\"madi\":");
        out.push_str(&ev.madi.to_string());
        out.push_str(",\"deliver_madi\":");
        out.push_str(&ev.deliver_madi.to_string());
        out.push_str(",\"accepted_madi\":");
        out.push_str(&packet.accept_madi.to_string());
        out.push_str(",\"target_madi\":");
        out.push_str(&packet.target_madi.to_string());
        out.push_str(",\"late\":");
        out.push_str(if packet.late { "true" } else { "false" });
        out.push_str(",\"dropped\":");
        out.push_str(if packet.dropped { "true" } else { "false" });
        out.push('}');
    }
    out.push_str("]}");
    out
}


pub(crate) struct ProjectSidecars<'a> {
    pub record: Option<&'a Path>,
    pub manifest: Option<&'a Path>,
    pub contract_evidence: Option<&'a Path>,
    pub proof: Option<&'a Path>,
    pub proof_cert_key: Option<&'a Path>,
    pub playback: Option<&'a Path>,
    pub playback_console: bool,
    pub playback_overlay: Option<&'a str>,
    pub playback_skin: Option<&'a Path>,
}

impl ProjectSidecars<'_> {
    fn verify_targets(
        &self, source: &Path, config: Option<&Path>, geoul: Option<&Path>, diagnostic: Option<&Path>,
    ) -> Result<(), String> {
        use crate::artifact_output::{existing_input_output_alias, preflight_artifact_targets, resolved_artifact_target_key};
        let targets: Vec<_> = [self.record, self.manifest, self.contract_evidence, self.proof].into_iter().flatten().collect();
        if targets.is_empty() {
            return Ok(());
        }
        let config = config.ok_or("E_GEOUL_PROJECT_SIDECARS 별도 기록과 실행 manifest에는 --project-recording이 필요합니다")?;
        let geoul = geoul.ok_or("E_GEOUL_PROJECT_SIDECARS --geoul-out이 필요합니다")?;
        let bundle_key = resolved_artifact_target_key(geoul)?;
        let within_bundle = format!("{}/", bundle_key.trim_end_matches('/'));
        let proof_sidecars: Vec<_> = self.proof.into_iter()
            .flat_map(|proof| crate::runtime_proof::runtime_proof_sidecar_paths(proof, self.proof_cert_key.is_some()))
            .collect();
        let mut preflight = targets;
        preflight.extend(proof_sidecars.iter().map(|path| path.as_path()));
        preflight.extend(diagnostic);
        preflight_artifact_targets(&preflight)?;
        let mut seen = std::collections::HashSet::new();
        for target in preflight {
            if let Some(key) = self.proof_cert_key.filter(|key| existing_input_output_alias(key, target)) {
                return Err(format!("E_PROOF_OUTPUT_ALIASES_KEY {} -> {}", key.display(), target.display()));
            }
            let key = resolved_artifact_target_key(target)?;
            if key == bundle_key || key.starts_with(&within_bundle) || !seen.insert(key) ||
                [source, config].into_iter().any(|path| existing_input_output_alias(path, target))
            {
                return Err(format!("E_GEOUL_PROJECT_OUTPUT_ALIAS {}", target.display()));
            }
        }
        Ok(())
    }
}

pub(crate) fn run_v1_tape(
    path: &str, tape_path: Option<&Path>, ticks: Option<u32>, seed: &str, delay: u64, legacy_trace: bool,
    geoul_out: Option<&Path>, diagnostic: Option<&Path>, project_recording: bool, legacy_geoul_output: bool, legacy_neutral_manifest: bool, sidecars: ProjectSidecars<'_>,
) -> Result<(), String> {
    if let Some(target) = sidecars.playback {
        use crate::artifact_output::resolved_artifact_target_key;
        let root = resolved_artifact_target_key(target)?;
        let prefix = format!("{}/", root.trim_end_matches('/'));
        if target.exists() {
            return Err(format!("E_BOGAE_PLAYBACK_OUTPUT_EXISTS {}", target.display()));
        }
        let geoul = geoul_out.ok_or("E_BOGAE_PLAYBACK_GEOUL_REQUIRED")?;
        let geoul_key = resolved_artifact_target_key(geoul)?;
        let geoul_prefix = format!("{}/", geoul_key.trim_end_matches('/'));
        for other in [Some(Path::new(path)), tape_path, sidecars.playback_skin, Some(geoul), diagnostic, sidecars.record,
            sidecars.manifest, sidecars.contract_evidence, sidecars.proof, sidecars.proof_cert_key,
        ].into_iter().flatten() {
            let key = resolved_artifact_target_key(other)?;
            if key == root || key.starts_with(&prefix) || root.starts_with(&geoul_prefix) {
                return Err(format!("E_BOGAE_PLAYBACK_OUTPUT_ALIAS {}", target.display()));
            }
        }
    }
    if let Some(target) = sidecars.playback {
        use crate::bogae_playback_workflow::OverlayConfig;
        let overlay = if sidecars.playback_console {
            None
        } else {
            Some(OverlayConfig::from_csv(sidecars.playback_overlay.unwrap_or_default())
                .map_err(|error| format!("E_BOGAE_PLAYBACK_OVERLAY {error}"))?)
        };
        let manifest_path = sidecars.manifest.ok_or("E_BOGAE_PLAYBACK_MANIFEST_REQUIRED")?;
        let mut manifest = None;
        crate::artifact_output::write_directory_artifact_atomic(target, |staging| {
            let mut playback = crate::bogae_playback_workflow::CommittedPlayback::create(staging, overlay)?;
            if let Some(skin) = sidecars.playback_skin {
                let overlay = overlay.ok_or("E_BOGAE_SKIN_WEB_REQUIRED")?;
                crate::bogae_playback_workflow::write_viewer_assets(staging, Some(skin), overlay)?;
            }
            run_v1_tape_with_playback(
                path, tape_path, ticks, seed, delay, legacy_trace, geoul_out, diagnostic,
                project_recording, legacy_geoul_output, legacy_neutral_manifest, sidecars,
                Some(&mut playback), Some(&mut manifest),
            )
        })?;
        let manifest = manifest.ok_or("E_BOGAE_PLAYBACK_MANIFEST_MISSING")?;
        crate::artifact_output::write_text_artifact_atomic(manifest_path, &manifest)
    } else {
        run_v1_tape_with_playback(
            path, tape_path, ticks, seed, delay, legacy_trace, geoul_out, diagnostic,
            project_recording, legacy_geoul_output, legacy_neutral_manifest, sidecars, None, None,
        )
    }
}

fn run_v1_tape_with_playback(
    path: &str, tape_path: Option<&Path>, ticks: Option<u32>, seed: &str, delay: u64, legacy_trace: bool,
    geoul_out: Option<&Path>, diagnostic: Option<&Path>, project_recording: bool, legacy_geoul_output: bool,
    legacy_neutral_manifest: bool, sidecars: ProjectSidecars<'_>,
    mut playback: Option<&mut crate::bogae_playback_workflow::CommittedPlayback<'_>>,
    deferred_manifest: Option<&mut Option<String>>,
) -> Result<(), String> {
    use ddonirang_core::seulgi::latency::LATENCY_DROP_POLICY_LATE_DROP;
    use serde_json::json;
    use std::io::Write;
    if ticks == Some(0) {
        return Err("E_CLI_OPTION_VALUE_INVALID --madi=0".into());
    }
    if tape_path.is_none() && (ticks.is_none() || delay != 0 || geoul_out.is_none()) {
        return Err("E_LEGACY_RECORD_NEUTRAL_INPUT: 입력 기록 없이 실행하려면 마디 수와 새 거울 경로를 지정하고 지연을 0으로 설정하세요".into());
    }
    if diagnostic.is_some_and(std::path::Path::exists) {
        return Err("E_CLI_OUTPUT_EXISTS: 지연 진단은 새 경로에만 기록합니다".into());
    }
    let seed = crate::native_worker::parse_seed(seed)?;
    let source = crate::native_worker::read_source(path)?;
    let tape = tape_path.map(crate::input_tape::read_input_tape).transpose()?;
    if project_recording && (ticks.is_none() || delay != 0 || geoul_out.is_none()) {
        return Err("E_GEOUL_PROJECT_RECORDING_OPTIONS 프로젝트 기록은 마디 수·지연 0·새 거울 경로가 필요합니다".into());
    }
    if project_recording && tape.as_ref().is_some_and(|tape| tape.version != 1) {
        return Err("E_LEGACY_LATENCY_TAPE_VERSION: 프로젝트 기록은 V1 입력 기록만 지원합니다".into());
    }
    let policy = if project_recording {
        RecordingPolicy::for_project(Path::new(path))?
    } else {
        RecordingPolicy::for_legacy_tape(tape.is_some())
    };
    sidecars.verify_targets(Path::new(path), policy.project_config.as_deref(), geoul_out, diagnostic)?;
    let lineage = policy.lineage.clone();
    let seals = (policy.detmath_seal_hash.clone(), policy.nuri_lock_hash.clone());
    let age_target = (project_recording || tape.is_none()).then_some(policy.age_target);
    let age_source = policy.age_source;
    let recording_age = policy.age_target;
    let display_recorded_output = project_recording && policy.trace_tier == TraceTier::Patch;
    let mut recording = geoul_out.map(|out| LatencyRecording::create(out, &source, delay, policy, sidecars.record.is_some())).transpose()?;
    use ddonirang_core::platform::{InputSnapshot, NuriWorld};
    let mut observe = recording.as_mut().map(|recording| {
        |input: &InputSnapshot, world: &NuriWorld| {
            recording.record(input, world)?;
            if let Some(viewer) = playback.as_deref_mut() {
                let state_hash = recording.last_state_hash.as_deref().ok_or("E_BOGAE_PLAYBACK_STATE")?;
                viewer.record(input.tick_id, state_hash, world)?;
            }
            Ok(())
        }
    });
    let mut contract_evidence = sidecars.contract_evidence.or(sidecars.proof).map(|_| {
        crate::runtime_surface::CommittedContractEvidence {
            proof_requested: sidecars.proof.is_some(),
            ..Default::default()
        }
    });
    let (mut summary, applied) = crate::runtime_surface::run_legacy_v1_tape_latency(
        &source, path, ticks, seed, tape.as_ref(), delay, legacy_trace || legacy_geoul_output || sidecars.manifest.is_some() || contract_evidence.is_some(), age_target, project_recording,
        display_recorded_output, observe.as_mut().map(|observe| observe as &mut crate::runtime_surface::LegacyLatencyObserver<'_>),
        contract_evidence.as_mut(),
    )?;
    let mut audit_hash = None;
    if let Some(recording) = recording {
        let (recorded_audit_hash, state_hash, steps) = recording.finish(legacy_neutral_manifest)?;
        audit_hash = Some(recorded_audit_hash);
        let bogae_hash = playback.as_deref().map(|viewer| viewer.finish(sidecars.playback_skin.is_some())).transpose()?;
        let mut outputs = Vec::new();
        if let Some(target) = sidecars.record {
            let steps = steps.as_deref().ok_or("E_GEOUL_RECORD_STEPS")?;
            let command = std::env::args().collect::<Vec<_>>().join(" ");
            outputs.push((target.to_path_buf(), crate::geoul_workflow::sealed_run_record(&lineage, &command, steps)?));
        }
        if let Some(target) = sidecars.manifest {
            let trace_hash = summary["trace_hash"].as_str().ok_or("E_RUN_MANIFEST_TRACE")?;
            let tick_count = summary["ticks_run"].as_u64().ok_or("E_RUN_MANIFEST_TICKS")?;
            let manifest = crate::geoul_workflow::sealed_run_manifest(
                path, seed, tick_count, &state_hash, trace_hash, &lineage, (age_source, recording_age), &seals, bogae_hash,
            )?;
            if let Some(deferred) = deferred_manifest {
                *deferred = Some(manifest);
            } else {
                outputs.push((target.to_path_buf(), manifest));
            }
        }
        if let Some(evidence) = contract_evidence {
            let trace = &summary["public_observation_trace"];
            let run_id = trace["run_id"].as_str().ok_or("E_RUN_CONTRACT_EVIDENCE_IDENTITY")?;
            let source_identity = trace["source_identity"].as_str().ok_or("E_RUN_CONTRACT_EVIDENCE_SOURCE")?;
            let trace_hash = summary["trace_hash"].as_str().ok_or("E_RUN_CONTRACT_EVIDENCE_TRACE")?;
            let ticks = summary["ticks_run"].as_u64().ok_or("E_RUN_CONTRACT_EVIDENCE_TICKS")?;
            let runtime_source = if evidence.exact_preprocessed_origin {
                summary["preprocessed_source"].as_str()
            } else {
                None
            };
            let diagnostics = crate::runtime_proof::contract_evidence_rows(&source, runtime_source, &evidence.events);
            let proof_rows = crate::runtime_proof::projected_contract_proof_rows(&diagnostics);
            let canonical = crate::runtime_surface::canonicalize_shared_source_with_supported_profile(
                &source, Some(crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY),
            ).ok().map(|output| json!({
                "method": "canon",
                "hash": format!("sha256:{}", crate::detjson::sha256_hex(output.ddn.as_bytes())),
            }));
            if let Some(target) = sidecars.proof {
                use crate::runtime_proof::{build_runtime_proof_document, build_solver_translation_document, prepare_runtime_proof, RuntimeProofEvidence};
                if !evidence.contract_only_proof || evidence.other_diagnostics
                    || !runtime_source.is_some_and(|text| crate::preprocess::LegacyCommentLocations::for_contract_evidence(&source, text).is_some())
                {
                    return Err("E_RUN_PROOF_INCOMPLETE_EVIDENCE 원문이나 실행 증거의 연결을 확정할 수 없습니다".into());
                }
                let canonical_hash = canonical.as_ref().and_then(|row| row["hash"].as_str())
                    .ok_or("E_RUN_PROOF_CANON")?;
                let contract_diags = proof_rows.clone().ok_or("E_RUN_PROOF_CONTRACT_SPAN")?;
                let proof = build_runtime_proof_document(RuntimeProofEvidence {
                    entry: path, seed, ticks,
                    ssot_version: crate::state_trace_wire::LEGACY_RUNTIME_SSOT_VERSION,
                    toolchain_version: env!("CARGO_PKG_VERSION"),
                    canonical_hash, canonical_hash_method: "canon",
                    state_hash: &state_hash, trace_hash,
                    trace_log_count: evidence.legacy_trace_output_count.ok_or("E_RUN_PROOF_TRACE_COUNT")?,
                    contract_diags, diagnostic_failures: Vec::new(),
                    solver_translation: build_solver_translation_document(Vec::new()),
                    proof_runtime_events: Vec::new(),
                    runtime_error: None,
                })?;
                outputs.extend(prepare_runtime_proof(target, &proof, sidecars.proof_cert_key)?);
            }
            if let Some(target) = sidecars.contract_evidence {
                let document = json!({
                    "schema": "ddn.internal.run_contract_evidence.v1",
                    "entry": path,
                    "run_id": run_id,
                    "source_identity": source_identity,
                    "runtime_source_sha256": runtime_source.map(|text| crate::detjson::sha256_hex(text.as_bytes())),
                    "column_encoding": "utf16_zero_based",
                    "ticks": ticks,
                    "state_hash": state_hash,
                    "trace_hash": trace_hash,
                    "audit_hash": audit_hash,
                    "contract_diags": diagnostics,
                    "proof_field_evidence": {
                        "contract_diags": proof_rows,
                        "canonical_body": canonical,
                        "trace_log_count": evidence.legacy_trace_output_count,
                    },
                });
                let text = serde_json::to_string_pretty(&document)
                    .map_err(|error| format!("E_RUN_CONTRACT_EVIDENCE_JSON {error}"))?;
                outputs.push((target.to_path_buf(), text + "\n"));
            }
        }
        if !outputs.is_empty() {
            let refs = outputs.iter().map(|(target, text)| (target.as_path(), text.as_str())).collect::<Vec<_>>();
            crate::artifact_output::write_text_artifacts_atomic(&refs)?;
        }
        summary["legacy_state_hash"] = json!(state_hash);
    }
    if let Some(destination) = diagnostic {
        let mut rows = json!({"level":"info","event":"run_config",
            "age_target_source":age_source,"age_target_value":recording_age.label(),
            "latency_madi":delay,"latency_drop_policy":LATENCY_DROP_POLICY_LATE_DROP,"tick":0,"seq":0}).to_string();
        rows.push('\n');
        for packet in applied {
            rows.push_str(&json!({"level":"info","event":"latency_schedule","file":path,
                "applied_madi":packet.target_madi,"accept_madi":packet.accept_madi,
                "target_madi":packet.target_madi,"late":packet.late,"dropped":packet.dropped,
                "drop_policy":LATENCY_DROP_POLICY_LATE_DROP}).to_string());
            rows.push('\n');
        }
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(destination)
            .map_err(|error| format!("E_CLI_LATENCY_DIAG {} {error}", destination.display()))?;
        file.write_all(rows.as_bytes())
            .map_err(|error| format!("E_CLI_LATENCY_DIAG {} {error}", destination.display()))?;
    }
    if legacy_geoul_output {
        let audit_hash = audit_hash.ok_or("E_GEOUL_PROJECT_RECORDING_OPTIONS 새 거울 경로가 필요합니다")?;
        let state_hash = summary["legacy_state_hash"].as_str().ok_or("E_LEGACY_RECORD_STATE")?;
        let trace_hash = summary["trace_hash"].as_str().ok_or("E_LEGACY_RECORD_TRACE")?;
        let display = if display_recorded_output {
            Some(summary["output_log_texts"].as_array().ok_or("E_LEGACY_RECORD_DISPLAY")?
                .iter()
                .map(|value| value.as_str().ok_or("E_LEGACY_RECORD_DISPLAY"))
                .collect::<Result<Vec<_>, _>>()?)
        } else { None };
        let mut stdout = std::io::stdout().lock();
        let write_error = |error| format!("E_CLI_LATENCY_SUMMARY {error}");
        writeln!(stdout, "audit_hash={audit_hash}").map_err(write_error)?;
        for text in display.into_iter().flatten() {
            writeln!(stdout, "{text}").map_err(write_error)?;
        }
        writeln!(stdout, "state_hash={state_hash}\ntrace_hash={trace_hash}").map_err(write_error)?;
        return Ok(());
    }
    let output = serde_json::to_string_pretty(&summary)
        .map_err(|error| format!("E_CLI_LATENCY_SUMMARY {error}"))?;
    writeln!(std::io::stdout().lock(), "{output}")
        .map_err(|error| format!("E_CLI_LATENCY_SUMMARY {error}"))
}


struct RecordingPolicy {
    lineage: StoredProductSsotLineage,
    age_target: AgeTarget,
    age_source: &'static str,
    project_config: Option<std::path::PathBuf>,
    detmath_seal_hash: String,
    nuri_lock_hash: String,
    det_tier: u32,
    trace_tier: TraceTier,
}

impl RecordingPolicy {
    fn for_legacy_tape(has_tape: bool) -> Self {
        Self {
            lineage: ProductSsotLineage::for_project_pin(ProjectSsotPin::Unspecified).to_stored(),
            age_target: if has_tape { crate::ddn_runtime::default_age_target() } else { AgeTarget::Age1 },
            age_source: "default",
            project_config: None,
            detmath_seal_hash: String::new(),
            nuri_lock_hash: String::new(),
            det_tier: 0,
            trace_tier: TraceTier::Off,
        }
    }

    fn for_project(source: &Path) -> Result<Self, String> {
        let path = source.canonicalize()
            .map_err(|err| format!("E_GEOUL_PROJECT_PATH {} {err}", source.display()))?;
        let config = path.ancestors().skip(1).map(|dir| dir.join("ddn.project.json"))
            .find(|path| path.is_file())
            .ok_or("E_GEOUL_PROJECT_REQUIRED 원문의 ddn.project.json이 필요합니다")?;
        let metadata = std::fs::read_to_string(&config)
            .map_err(|err| format!("E_GEOUL_PROJECT_READ {} {err}", config.display()))?;
        let metadata: serde_json::Value = serde_json::from_str(&metadata)
            .map_err(|err| format!("E_GEOUL_PROJECT_JSON {} {err}", config.display()))?;
        if !metadata.is_object() {
            return Err(format!("E_GEOUL_PROJECT_JSON {} 작품 설정은 객체여야 합니다", config.display()));
        }
        let field = |key: &str| metadata.get(key).map(|value| value.as_str().ok_or_else(||
            format!("E_GEOUL_PROJECT_FIELD {} {key} 문자열이 필요합니다", config.display()))).transpose();
        let pin = crate::ssot_lineage::validate_project_ssot_pin(
            field("ssot_requires")?, field("ssot_bundle_hash")?,
        )?;
        if pin != ProjectSsotPin::Current {
            return Err("E_GEOUL_PROJECT_PIN 검증된 SSOT 판본과 묶음 해시가 필요합니다".into());
        }
        let age_text = field("age_target")?
            .ok_or("E_PROJECT_AGE_TARGET_INVALID 작품 AGE가 필요합니다")?;
        let age_target = AgeTarget::parse(age_text).ok_or_else(|| format!(
            "E_PROJECT_AGE_TARGET_INVALID ddn.project.json age_target 오류: {age_text}"
        ))?;
        if age_target != AgeTarget::Age2 || field("det_tier")? != Some("D-STRICT")
            || field("openness")? != Some("closed") || metadata.get("lang_mode").is_some()
        {
            return Err("E_GEOUL_PROJECT_POLICY 이 기록 입구는 기본 언어모드·AGE2·D-STRICT·closed만 지원합니다".into());
        }
        let trace_tier = match field("trace_tier")? {
            Some("T-OFF") => TraceTier::Off,
            Some("T-PATCH") => TraceTier::Patch,
            _ => return Err("E_GEOUL_PROJECT_TRACE 작품 기록은 T-OFF와 T-PATCH만 지원합니다".into()),
        };
        Ok(Self {
            lineage: ProductSsotLineage::for_project_pin(pin).to_stored(),
            age_target,
            age_source: "project",
            project_config: Some(config.clone()),
            detmath_seal_hash: field("detmath_seal_hash")?.unwrap_or("").trim().to_string(),
            nuri_lock_hash: field("nuri_lock_hash")?.unwrap_or("").trim().to_string(),
            det_tier: 1,
            trace_tier,
        })
    }
}

pub(crate) fn run_closed_project_default(
    path: &Path,
    trace_tier: &str,
    display_parse_warnings: bool,
    legacy_pack_display: bool,
    legacy_error_display: bool,
    madi: Option<u32>,
    seed: Option<&str>,
    sam: Option<&Path>,
    age_target: Option<&str>,
    solveplan_out: Option<&Path>,
    bogae_out: Option<&Path>,
    bogae_codec: Option<crate::bogae_bdl::BogaeCodec>,
    state: &[String],
) -> Result<(), String> {
    let explicit_age = age_target.map(|text| {
        AgeTarget::parse(text).ok_or_else(|| format!("E_CLI_AGE_TARGET age_target 오류: {text}"))
    }).transpose()?;
    let policy = RecordingPolicy::for_project(path)?;
    if explicit_age.is_some_and(|age| age != policy.age_target) {
        return Err("E_CLOSED_PROJECT_AGE_UNSUPPORTED 이 실행 입구의 명시 AGE는 작품의 승인된 AGE와 같아야 합니다".into());
    }
    let age_source = if explicit_age.is_some() { "cli" } else { policy.age_source };
    if trace_tier != "T-PATCH" || policy.trace_tier != TraceTier::Patch {
        return Err("E_CLOSED_PROJECT_DEFAULT_TRACE: 프로젝트와 요청 모두 T-PATCH여야 합니다".into());
    }
    let file = path.to_str().ok_or("E_CLOSED_PROJECT_DEFAULT_PATH")?;
    if solveplan_out.is_some() && bogae_out.is_some() {
        return Err("E_CLOSED_PROJECT_OUTPUT_COMBINATION 산출물은 한 종류씩 요청해야 합니다".into());
    }
    if let Some(output) = solveplan_out.or(bogae_out) {
        use crate::artifact_output::{existing_input_output_alias, resolved_artifact_target_key};
        let diagnostic = Path::new(ddonirang_core::signals::DEFAULT_DIAG_PATH);
        if existing_input_output_alias(path, output)
            || policy.project_config.as_deref().is_some_and(|config| existing_input_output_alias(config, output))
            || resolved_artifact_target_key(diagnostic)? == resolved_artifact_target_key(output)?
        {
            let code = if solveplan_out.is_some() { "E_SOLVEPLAN_OUTPUT_CONFLICT" } else { "E_BOGAE_OUTPUT_CONFLICT" };
            return Err(format!("{code} 원문·작품 설정·실행 로그를 덮어쓸 수 없습니다"));
        }
        crate::artifact_output::preflight_artifact_targets(&[output])?;
    }
    let source = crate::native_worker::read_source(file)?;
    crate::open_policy_file::load_open_policy(path)
        .map_err(|message| format!("E_OPEN_POLICY {message}"))?;
    let seed = seed.map(crate::native_worker::parse_seed).transpose()?.unwrap_or(0);
    let input_tape = sam.map(crate::input_tape::read_input_tape).transpose()?;
    let initial = if state.is_empty() {
        None
    } else {
        if solveplan_out.is_some() || bogae_out.is_some() {
            return Err("E_CLOSED_PROJECT_OUTPUT_INITIAL_STATE 초기 자원과 산출물 경로의 동시 요청은 지원하지 않습니다".into());
        }
        Some(crate::native_run_request::parse_initial_state(file, state, |resolved| {
            std::fs::read_to_string(resolved)
                .map_err(|error| format!("E_INIT_STATE_FILE {} {error}", resolved.display()))
        })?)
    };
    let mut solveplan = None;
    let mut bogae = None;
    let mut failed_parse_warnings = Vec::new();
    let (mut summary, applied) = crate::runtime_surface::run_closed_project_default_summary(
        &source,
        file,
        explicit_age.unwrap_or(policy.age_target),
        age_source,
        madi,
        seed,
        input_tape.as_ref(),
        solveplan_out.map(|_| &mut solveplan),
        bogae_out.map(|_| (bogae_codec.unwrap_or(crate::bogae_bdl::BogaeCodec::Bdl1), &mut bogae)),
        initial.as_ref(),
        legacy_pack_display,
        legacy_error_display,
        (display_parse_warnings && legacy_error_display).then_some(&mut failed_parse_warnings),
    ).map_err(|error| {
        for warning in &failed_parse_warnings {
            eprintln!("warning: {} {}", warning.code, warning.message);
        }
        match append_legacy_execution_diagnostic(file, &source, &error, legacy_error_display) {
            Ok(Some(display)) if legacy_error_display => display,
            Ok(_) => error,
            Err(write_error) => {
                eprintln!("E_DIAG_WRITE {write_error}");
                error
            }
        }
    })?;
    if let Some(output) = solveplan_out {
        let text = solveplan.ok_or("E_SOLVEPLAN_OUTPUT_MISSING")?;
        crate::artifact_output::write_text_artifact_atomic(output, &text)?;
    }
    if let Some(output) = bogae_out {
        use crate::bogae_bdl::{encode_cli_output, BogaeCodec, CmdPolicyConfig};
        let drawlist = bogae.ok_or("E_BOGAE_OUTPUT_MISSING")?;
        let (encoded, _) = encode_cli_output(
            drawlist, CmdPolicyConfig::none(), bogae_codec.unwrap_or(BogaeCodec::Bdl1),
        ).map_err(|error| error.message())?;
        crate::artifact_output::write_binary_artifact_atomic(output, &encoded.detbin)?;
        summary["bogae_hash"] = encoded.hash.into();
    }
    if !applied.is_empty() {
        let rows = latency_schedule_diag(file, &applied);
        use std::io::Write;
        let result = std::fs::OpenOptions::new()
            .append(true)
            .open(ddonirang_core::signals::DEFAULT_DIAG_PATH)
            .and_then(|mut file| file.write_all(rows.as_bytes()));
        if let Err(error) = result {
            eprintln!("E_DIAG_WRITE {error}");
        }
    }
    if display_parse_warnings {
        if let Some(warnings) = summary["parse_warnings"].as_array() {
            for warning in warnings {
                if let (Some(code), Some(message)) =
                    (warning["code"].as_str(), warning["message"].as_str())
                {
                    eprintln!("warning: {code} {message}");
                }
            }
        }
    }
    println!("{}", summary);
    Ok(())
}

fn append_legacy_execution_diagnostic(
    path: &str, source: &str, error: &str, legacy_error_display: bool,
) -> Result<Option<String>, String> {
    use crate::state_trace_wire::escape_json_string_contents as escape;
    use std::io::Write;
    let Ok(diagnostic) = serde_json::from_str::<serde_json::Value>(error) else { return Ok(None); };
    let Some(code @ ("E_RUNTIME_CONTINUE_OUTSIDE_FOREACH" | "E_RUNTIME_TYPE_MISMATCH"
        | "E_MATH_DOMAIN" | "E_INPUTKEY_MISSING" | "E_CALC_NUMERIC_BAD_STEP" | "E_UNIT_MISMATCH" | "E_PACK" | "E_RUNTIME_ITERABLE_REQUIRED")) =
        diagnostic["code"].as_str() else { return Ok(None); };
    let Some(before) = diagnostic["source_span"]["start"].as_u64()
        .and_then(|start| usize::try_from(start).ok())
        .and_then(|start| source.get(..start)) else { return Ok(None); };
    let numeric_step = code == "E_CALC_NUMERIC_BAD_STEP";
    let legacy_unit = code == "E_UNIT_MISMATCH";
    let legacy_grid = code == "E_PACK";
    let legacy_range = code == "E_MATH_DOMAIN"
        && diagnostic["message"].as_str() == Some(crate::ddn_runtime::RANGE_ZERO_STEP_MESSAGE);
    let legacy_iterable = code == "E_RUNTIME_ITERABLE_REQUIRED";
    if (numeric_step || legacy_unit || legacy_grid || legacy_range || legacy_iterable) && !legacy_error_display {
        return Ok(None);
    }
    let (code, message) = if numeric_step {
        let Some(message) = diagnostic["message"].as_str() else { return Ok(None); };
        let reason = match message {
            "E_CALC_NUMERIC_BAD_STEP: 미분.중앙차분 스텝은 0이 될 수 없습니다" => "스텝은 0이 될 수 없습니다",
            "E_CALC_NUMERIC_BAD_STEP: 적분.사다리꼴 스텝은 0보다 커야 합니다" => "스텝은 0보다 커야 합니다",
            _ => return Ok(None),
        };
        ("E_MATH_DOMAIN", format!("E_CALC_NUMERIC_BAD_STEP: {reason}"))
    } else if legacy_iterable {
        ("E_RUNTIME_TYPE_MISMATCH", "타입 불일치: iterable list/set/map".to_owned())
    } else if legacy_unit {
        (code, "단위가 맞지 않습니다".to_string())
    } else if code == "E_RUNTIME_TYPE_MISMATCH" {
        let (Some(expected), Some(actual)) = (diagnostic["expected"].as_str(), diagnostic["actual"].as_str())
        else { return Ok(None); };
        // Historical report names for the same leaves. Structured diagnostics
        // retain the common type labels and exact declaration address.
        let actual = match actual {
            "글" => "string",
            "바른수" => "integer",
            "나눔수" | "곱수" => actual,
            _ => return Ok(None),
        };
        (code, format!("타입 불일치: 기대={expected} 실제={actual}"))
    } else {
        let Some(message) = diagnostic["message"].as_str() else { return Ok(None); };
        (code, message.to_string())
    };
    let line = before.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    let log_path = Path::new(ddonirang_core::signals::DEFAULT_DIAG_PATH);
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(log_path)
        .map_err(|error| error.to_string())?;
    writeln!(log,
        "{{\"level\":\"error\",\"code\":\"{code}\",\"file\":\"{}\",\"line\":{line},\"col\":{column},\"message\":\"{}\"}}",
        escape(path), escape(&message)).map_err(|error| error.to_string())?;
    let legacy_bracket = legacy_error_display && code == "E_MATH_DOMAIN"
        && message == crate::fixed_trapezoid::BISECTION_BRACKET_MESSAGE;
    Ok((numeric_step || legacy_bracket || legacy_unit || legacy_grid || legacy_range || legacy_iterable
        || code == "E_INPUTKEY_MISSING")
        .then(|| format!("{code} {path}:{line}:{column} {message}")))
}

fn latency_schedule_diag(
    path: &str,
    applied: &[ddonirang_core::seulgi::latency::ScheduledPacket],
) -> String {
    use ddonirang_core::seulgi::latency::LATENCY_DROP_POLICY_LATE_DROP;
    use crate::state_trace_wire::escape_json_string_contents;
    use std::fmt::Write;
    let mut rows = String::new();
    let file = escape_json_string_contents(path);
    for packet in applied {
        writeln!(
            rows,
            "{{\"level\":\"info\",\"event\":\"latency_schedule\",\"file\":\"{}\",\"applied_madi\":{},\"accept_madi\":{},\"target_madi\":{},\"late\":{},\"dropped\":{},\"drop_policy\":\"{}\"}}",
            file,
            packet.target_madi,
            packet.accept_madi,
            packet.target_madi,
            packet.late,
            packet.dropped,
            LATENCY_DROP_POLICY_LATE_DROP,
        ).expect("writing to String cannot fail");
    }
    rows
}

struct LatencyRecording<'a> {
    output: &'a Path,
    writer: crate::geoul_bundle::GeoulBundleWriter,
    lineage: StoredProductSsotLineage,
    trace_tier: TraceTier,
    project_recording: bool,
    held: u16,
    last_state_hash: Option<String>,
    recorded_steps: Option<Vec<(u64, String)>>,
}

impl<'a> LatencyRecording<'a> {
    fn create(output: &'a Path, source: &str, delay: u64, policy: RecordingPolicy, record_steps: bool) -> Result<Self, String> {
        use crate::geoul_bundle::{AuditHeader, GeoulBundleWriter, DEFAULT_CHECKPOINT_STRIDE};
        use std::fs;

        if let Some(parent) = output.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| format!("E_GEOUL_INIT {} {e}", output.display()))?;
        }
        fs::create_dir(output).map_err(|e| format!("E_GEOUL_INIT {} {e}", output.display()))?;
        let lineage = policy.lineage;
        let header = AuditHeader::new(policy.det_tier, policy.trace_tier.as_u32(), 1, 0);
        let mut writer = GeoulBundleWriter::create(output, header, DEFAULT_CHECKPOINT_STRIDE,
            &lineage.ssot_version, &lineage.toolchain_version)
            .map_err(|e| format!("E_GEOUL_INIT {} {e}", output.display()))?;
        fs::write(output.join("entry.ddn"), source.as_bytes())
            .map_err(|e| format!("E_GEOUL_ENTRY_WRITE {} {e}", output.display()))?;
        writer.set_entry("entry.ddn", &format!("blake3:{}", blake3::hash(source.as_bytes())));
        writer.set_age_target(policy.age_source, policy.age_target.label());
        writer.set_seulgi_latency_madi(delay);
        writer.set_seulgi_latency_drop_policy(ddonirang_core::seulgi::latency::LATENCY_DROP_POLICY_LATE_DROP);
        Ok(Self { output, writer, lineage, trace_tier: policy.trace_tier, project_recording: policy.age_source == "project", held: 0, last_state_hash: None, recorded_steps: record_steps.then(Vec::new) })
    }

    fn record(&mut self, input: &ddonirang_core::platform::InputSnapshot,
        world: &ddonirang_core::platform::NuriWorld) -> Result<(), String> {
        use crate::geoul_snapshot::{encode_input_snapshot, snapshot_from_held_mask};
        use crate::input_tape::{runtime_keys_to_tape_mask, tape_mask_to_runtime_keys};

        let held = runtime_keys_to_tape_mask(input.keys_pressed);
        if tape_mask_to_runtime_keys(held) != input.keys_pressed
            || input.dt != crate::input_receipt::alpha_host_dt()
            || !input.last_key_name.is_empty() || input.pointer_x_i32 != 0 || input.pointer_y_i32 != 0
            || !input.ai_injections.is_empty() || !input.net_events.is_empty()
        {
            return Err(format!("E_GEOUL_V1_INPUT_UNSUPPORTED madi={}", input.tick_id));
        }
        let mut snapshot = snapshot_from_held_mask(input.tick_id, input.rng_seed, held, self.held);
        snapshot.frame_source = input.frame_source;
        let state = crate::replay_observation::legacy_numeric_state(world, true)?;
        let hash = blake3::hash(&state);
        let patch = (self.trace_tier == TraceTier::Patch).then_some(hash.as_bytes().as_slice());
        let payload = crate::geoul_bundle::GeoulFramePayload { patch, alrim: None, full: None };
        self.writer.record_frame(input.tick_id, &encode_input_snapshot(&snapshot), &state, payload)
            .map_err(|e| format!("E_GEOUL_RECORD {} {e}", self.output.display()))?;
        self.held = held;
        let state_hash = format!("blake3:{hash}");
        if let Some(steps) = &mut self.recorded_steps {
            steps.push((input.tick_id, state_hash.clone()));
        }
        self.last_state_hash = Some(state_hash);
        Ok(())
    }

    fn finish(self, legacy_neutral_manifest: bool) -> Result<(String, String, Option<Vec<(u64, String)>>), String> {
        let last_state_hash = self.last_state_hash.ok_or("E_REPLAY_EMPTY_LOG geoul 로그에 프레임이 없습니다")?;
        if legacy_neutral_manifest {
            let summary = self.writer.finish_legacy_bundle(&self.lineage)
                .map_err(|e| format!("E_GEOUL_FINISH {} {e}", self.output.display()))?;
            return Ok((summary.audit_hash, last_state_hash, self.recorded_steps));
        }
        let summary = self.writer.finish().map_err(|e| format!("E_GEOUL_FINISH {} {e}", self.output.display()))?;
        if self.project_recording {
            crate::replay_admission::seal_written_project_recording(self.output, &self.lineage)?;
        } else {
            crate::replay_admission::seal_written_branch(self.output, &self.lineage)?;
        }
        Ok((summary.audit_hash, last_state_hash, self.recorded_steps))
    }
}
