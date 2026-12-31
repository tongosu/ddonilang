use std::path::Path;
use crate::artifact_output::{existing_input_output_alias, write_artifact_set_atomic, ArtifactPayload};
use crate::proof_workflow::{read_json_proof_report, try_verify_source_path, verify_rewrite_step, verify_serialized_proof};

pub fn run_verify(input: &Path, out: Option<&Path>) -> Result<(), String> {
    if try_verify_source_path(input, out)? {
        return Ok(());
    }
    report_json_proof(input, out, "proof_valid")
}

pub fn run_replay(input: &Path, out: Option<&Path>) -> Result<(), String> {
    report_json_proof(input, out, "proof_replay_valid")
}

fn report_json_proof(input: &Path, out: Option<&Path>, result_name: &str) -> Result<(), String> {
    let report = read_json_proof_report(input)?;
    if let Some(path) = out {
        if existing_input_output_alias(input, path) {
            return Err(format!("E_PROOF_OUTPUT_ALIASES_INPUT {} -> {}", input.display(), path.display()));
        }
    }
    write_report(&report, out)?;
    println!("{result_name}={} kind={}", report.valid, report.kind);
    Ok(())
}

pub fn run_prove_symbolic_eq(lhs: &str, rhs: &str, out: Option<&Path>) -> Result<(), String> {
    let cert = ddonirang_symbolic::prove_equivalent(lhs, rhs)?;
    let report = verify_serialized_proof(&cert)?;
    if let Some(path) = out {
        write_artifact_set_atomic(&[ArtifactPayload {target: path, bytes: ddonirang_symbolic::to_detjson(&cert)?.as_bytes()}])?;
    }
    println!(
        "proof_tactic_ok={} kind={} equivalent={}",
        report.valid, report.kind, cert.equivalent
    );
    Ok(())
}

pub fn run_rewrite_chain(from: &str, to: &str, out: Option<&Path>) -> Result<(), String> {
    let (proof, report) = verify_rewrite_step(from, to)?;
    if let Some(path) = out {
        write_artifact_set_atomic(&[ArtifactPayload {
            target: path,
            bytes: serde_json::to_string_pretty(&proof).map_err(|e| e.to_string())?.as_bytes(),
        }])?;
    }
    println!("proof_rewrite_ok={} kind={}", report.valid, report.kind);
    Ok(())
}

pub fn run_prove_relation_eq(
    first_lhs: &str,
    first_rhs: &str,
    second_lhs: &str,
    second_rhs: &str,
    out: Option<&Path>,
) -> Result<(), String> {
    let cert = ddonirang_symbolic::prove_relation_equivalent(
        first_lhs, first_rhs, second_lhs, second_rhs,
    )?;
    let report = verify_serialized_proof(&cert)?;
    if let Some(path) = out {
        write_artifact_set_atomic(&[ArtifactPayload {target: path, bytes: ddonirang_symbolic::to_detjson(&cert)?.as_bytes()}])?;
    }
    println!(
        "proof_relation_ok={} kind={} equivalent={}",
        report.valid, report.kind, cert.equivalent
    );
    Ok(())
}

fn write_report(report: &ddonirang_proof::VerifyReport, out: Option<&Path>) -> Result<(), String> {
    if let Some(path) = out {
        write_artifact_set_atomic(&[ArtifactPayload {target: path, bytes: ddonirang_proof::to_detjson(report)?.as_bytes()}])?;
    }
    Ok(())
}
