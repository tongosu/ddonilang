use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Component, Path, PathBuf};

const PRODUCT_INPUTS: &str = include_str!("runtime_source_inputs.txt");

// The draft cost-table seal covers the current declaration registry and
// meter implementation. It is intentionally conservative about edits inside
// these modules. The whole-engine source fingerprint remains a separate field.
const COST_TABLE_INPUTS: &[&str] = &[
    // Solver and event owners determine exactly where metered callbacks run.
    "tools/common-cli/core/src/solver_rk4.rs",
    "tools/common-cli/lang/src/stdlib.rs",
    "tools/common-cli/lang/src/stdlib/builtin_registry.rs",
    "tools/common-cli/numeric/src/exact_decimal.rs",
    "tools/common-cli/numeric/src/exact_statistics.rs",
    "tools/common-cli/numeric/src/exact_work.rs",
    "tools/common-cli/tool/src/logical_input_tape.rs",
    "tools/common-cli/tool/src/runtime_surface/native_madi_archive.rs",
    "tools/common-cli/tool/src/model_runtime/event_batch.rs",
    "tools/common-cli/tool/src/model_runtime/exact_projection.rs",
    "tools/common-cli/tool/src/model_runtime/preparation.rs",
    "tools/common-cli/tool/src/model_runtime/time_model/preparation.rs",
    "tools/common-cli/tool/src/model_runtime/time_model/projection.rs",
    "tools/common-cli/tool/src/work_cost.rs",
];

const COST_OPERATIONS: &[&str] = &[
    ".charge_", ".note_committed_madi(", ".note_external_events(",
    "builtin_work_cost_rule(", "WorkCostMeter::canonical_signed_magnitude_bytes(",
];

fn hash_field(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("tool manifest"));
    let repository = manifest
        .ancestors()
        .nth(3)
        .expect("tool must be in tools/common-cli/tool");
    println!("cargo:rerun-if-changed=runtime_source_inputs.txt");

    // Frame sorted logical paths and file contents independently of the checkout location.
    let mut hash = Sha256::new();
    hash.update(b"ddn runtime product inputs v2\0");
    let mut cost_hash = Sha256::new();
    cost_hash.update(b"ddn work cost table sources v1\0");
    let mut previous = "";
    for key in PRODUCT_INPUTS.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
        assert!(key > previous, "runtime input list must be sorted and unique: {key}");
        assert!(
            !key.contains('\\') && !key.contains(':')
                && Path::new(key).components().all(|part| matches!(part, Component::Normal(_))),
            "invalid runtime input path: {key}",
        );
        previous = key;
        let path = repository.join(key);
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes = fs::read(path).unwrap_or_else(|error| panic!("runtime input {key}: {error}"));
        hash_field(&mut hash, key.as_bytes());
        hash_field(&mut hash, &bytes);
        if key.ends_with(".rs") {
            let source = std::str::from_utf8(&bytes).unwrap_or_else(|error| panic!("runtime input {key}: {error}"));
            if COST_TABLE_INPUTS.contains(&key) || COST_OPERATIONS.iter().any(|operation| source.contains(operation)) {
                hash_field(&mut cost_hash, key.as_bytes());
                hash_field(&mut cost_hash, source.replace("\r\n", "\n").as_bytes());
            }
        }
    }
    assert!(!previous.is_empty(), "runtime input list is empty");
    println!("cargo:rustc-env=DDN_RUNTIME_SOURCE_SHA256={:x}", hash.finalize());

    println!("cargo:rustc-env=DDN_WORK_COST_TABLE_SHA256={:x}", cost_hash.finalize());
}
