use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Component, Path, PathBuf};

const PRODUCT_INPUTS: &str = include_str!("runtime_source_inputs.txt");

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
        hash.update((key.len() as u64).to_le_bytes());
        hash.update(key.as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    assert!(!previous.is_empty(), "runtime input list is empty");
    println!("cargo:rustc-env=DDN_RUNTIME_SOURCE_SHA256={:x}", hash.finalize());
}
