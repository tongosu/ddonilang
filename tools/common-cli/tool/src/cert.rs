use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::artifact_output::{existing_input_output_alias, write_text_artifact_atomic};
use crate::cert_workflow::{build_signed_manifest, generate_key_documents, verify_proof_certificate_with_report, CERT_ALGO};

pub use crate::cert_workflow::{build_signed_manifest_json, run_verify};

pub fn run_keygen(out_dir: &Path, seed: Option<&str>) -> Result<(), String> {
    fs::create_dir_all(out_dir).map_err(|e| {
        format!(
            "E_CERT_KEYGEN_OUT_DIR create out dir failed {} ({})",
            out_dir.display(),
            e
        )
    })?;

    let (private_doc, public_doc) = generate_key_documents(seed, out_dir);

    let private_out = out_dir.join("cert_private.key");
    let public_out = out_dir.join("cert_public.key");
    write_json(&private_out, &private_doc)?;
    write_json(&public_out, &public_doc)?;

    println!("cert_keygen_out={}", out_dir.display());
    println!("cert_private_key={}", private_out.display());
    println!("cert_public_key={}", public_out.display());
    println!("cert_pubkey={}:{}", CERT_ALGO, public_doc.public_key);
    Ok(())
}

pub fn run_sign(input: &Path, key: &Path, out: &Path) -> Result<(), String> {
    let source_bytes = fs::read(input).map_err(|e| {
        format!(
            "E_CERT_SIGN_INPUT_READ read input failed {} ({})",
            input.display(),
            e
        )
    })?;
    let manifest = build_signed_manifest(input, &source_bytes, key)?;
    write_derived_json(out, &manifest, &[input, key])?;

    println!("cert_sign_out={}", out.display());
    println!("cert_subject_hash={}", manifest.subject_hash);
    println!("cert_pubkey={}", manifest.pubkey);
    Ok(())
}

pub fn run_verify_proof_certificate(input: &Path, out: Option<&Path>) -> Result<(), String> {
    verify_proof_certificate_with_report(input, out, |path, report, source_proof| {
        write_derived_json(path, report, &[input, source_proof])
    })
}

fn write_derived_json<T: Serialize>(
    output: &Path,
    payload: &T,
    inputs: &[&Path],
) -> Result<(), String> {
    if let Some(input) = inputs.iter().find(|input| existing_input_output_alias(input, output)) {
        return Err(format!(
            "E_CERT_OUTPUT_ALIASES_INPUT {} -> {}",
            input.display(),
            output.display()
        ));
    }
    let text = serde_json::to_string_pretty(payload)
        .map_err(|err| format!("E_CERT_JSON_SERIALIZE {err}"))?;
    write_text_artifact_atomic(output, &format!("{text}\n"))
}

fn write_json<T: Serialize>(path: &Path, payload: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "E_CERT_OUT_DIR create parent failed {} ({})",
                parent.display(),
                e
            )
        })?;
    }
    let text = serde_json::to_string_pretty(payload)
        .map_err(|e| format!("E_CERT_JSON_SERIALIZE {}", e))?;
    fs::write(path, format!("{text}\n"))
        .map_err(|e| format!("E_CERT_OUT_WRITE write failed {} ({})", path.display(), e))
}
