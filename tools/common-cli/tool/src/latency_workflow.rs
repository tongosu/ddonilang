use std::path::Path;

pub use ddonirang_core::seulgi::latency::LatencyMode;
use ddonirang_core::seulgi::latency::{
    build_replay_header, simulate, LatencyEvent, LatencyPolicy, LatencySchedule, ScheduledPacket,
};

use crate::artifact_output::{require_file_artifact_target, write_text_artifact_atomic};
use crate::runtime_surface::sha256_hex;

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
        require_file_artifact_target(path)?;
        write_text_artifact_atomic(path, &detjson)?;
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

#[doc(hidden)]
pub fn append_run_config_diag(
    path: &Path,
    age_target_source: &str,
    age_target: &str,
    latency_madi: u64,
) -> Result<(), String> {
    use crate::state_trace_wire::escape_json_string_contents as escape_json;
    use std::io::Write;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = format!(
        "{{\"level\":\"info\",\"event\":\"run_config\",\"age_target_source\":\"{}\",\"age_target_value\":\"{}\",\"latency_madi\":{},\"latency_drop_policy\":\"{}\",\"tick\":0,\"seq\":0}}\n",
        escape_json(age_target_source),
        escape_json(age_target),
        latency_madi,
        ddonirang_core::seulgi::latency::LATENCY_DROP_POLICY_LATE_DROP,
    );
    let mut file_handle = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file_handle
        .write_all(json.as_bytes())
        .map_err(|e| e.to_string())
}
