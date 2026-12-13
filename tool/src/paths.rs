use std::path::PathBuf;

pub fn build_dir() -> PathBuf {
    std::env::var_os("DDN_BUILD_ROOT")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| std::env::temp_dir().join("ddonilang"))
}

#[allow(dead_code)]
pub fn out_dir() -> PathBuf {
    build_dir().join("out")
}
