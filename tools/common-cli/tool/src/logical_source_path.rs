//! Source locations for portable execution evidence. Diagnostics keep the input path.

use crate::local_project::normalize_project_path;

pub(crate) fn for_evidence(source_path: &str) -> Result<String, String> {
    let slash_path = source_path.replace('\\', "/");
    let physical = slash_path.starts_with('/') || slash_path.as_bytes().get(1) == Some(&b':');
    if !physical {
        // A virtual project supplies a checked project-relative path.
        return normalize_project_path(&slash_path).map_err(|error| error.to_string());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = std::path::Path::new(source_path);
        if path.is_absolute() {
            if let Some(relative) = relative_disk_source(path)? {
                return Ok(relative);
            }
        }
    }
    let name = slash_path.rsplit('/').next().unwrap_or_default();
    normalize_project_path(name).map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn relative_disk_source(path: &std::path::Path) -> Result<Option<String>, String> {
    let Some(root) = checked_disk_project_root(path)? else {
        return Ok(None);
    };
    let relative = path.strip_prefix(root).expect("ancestor is a prefix");
    let logical = relative
        .to_str()
        .ok_or_else(|| {
            format!("E_PROJECT_SOURCE_PATH 원문 경로가 UTF-8이 아닙니다. {}", path.display())
        })?
        .replace('\\', "/");
    normalize_project_path(&logical).map(Some).map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn checked_disk_project_root(path: &std::path::Path) -> Result<Option<&std::path::Path>, String> {
    use crate::local_project::{PROJECT_JSON_FILE, PROJECT_ROOT_FILE};
    let mut roots = path.ancestors().skip(1).filter(|dir| {
        dir.join(PROJECT_JSON_FILE).is_file() || dir.join(PROJECT_ROOT_FILE).is_file()
    });
    let Some(project_root) = roots.next() else {
        return Ok(None);
    };
    let owned = path.canonicalize().map_err(|error| {
        format!("E_PROJECT_SOURCE_PATH {} {error}", path.display())
    })?;
    // A nested marker reached through a link must not hide an enclosing root.
    for root in std::iter::once(project_root).chain(roots) {
        let canonical_root = root.canonicalize().map_err(|error| {
            format!("E_PROJECT_SOURCE_PATH {} {error}", root.display())
        })?;
        if !owned.starts_with(canonical_root) {
            return Err(format!(
                "E_PROJECT_PATH_ESCAPE 작품 뿌리 밖 원문은 읽을 수 없습니다. {}",
                path.display()
            ));
        }
    }
    Ok(Some(project_root))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn check_disk_source(path: &std::path::Path) -> Result<std::path::PathBuf, String> {
    if path.components().any(|part| part == std::path::Component::ParentDir) {
        let unresolved = std::env::current_dir()
            .map_err(|error| format!("E_PROJECT_SOURCE_PATH {} {error}", path.display()))?
            .join(path);
        // Check the original ancestors before Windows removes parent components.
        checked_disk_project_root(&unresolved)?;
    }
    let absolute = std::path::absolute(path).map_err(|error| {
        format!("E_PROJECT_SOURCE_PATH {} {error}", path.display())
    })?;
    checked_disk_project_root(&absolute)?;
    Ok(absolute)
}
