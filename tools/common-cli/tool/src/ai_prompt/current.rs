use super::{is_version_like, reject_bundle_input_alias};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Component, Path, PathBuf};

const LIVE: &str = "LIVE_CURRENT_OWNER_APPROVED";
const FAMILY: &str = "docs/ssot/ssot";
const CURRENT: [&str; 2] = ["docs/ssot/CURRENT.md", "docs/ssot/ssot/CURRENT.md"];

#[derive(PartialEq, Eq)]
struct Pointer {
    version: String,
    status: String,
    index: PathBuf,
    manifest: PathBuf,
    seal: PathBuf,
    approval: PathBuf,
    activation: PathBuf,
}

#[derive(Deserialize)]
struct Approval {
    version: String,
    manifest_sha256: String,
    seal_sha256: String,
    aggregate_sha256: String,
}

#[derive(Deserialize)]
struct Activation {
    status: String,
    version: String,
    authority: String,
    approval_sha256: String,
    two_current_pointers: String,
    manifest_sha256: String,
    seal_sha256: String,
    aggregate_generated_sha256: String,
}

#[derive(Deserialize)]
struct Fixture {
    version: String,
    manifest_relative: String,
    seal_relative: String,
    header_relative: String,
    manifest_sha256: String,
    seal_sha256: String,
    header_sha256: String,
    aggregate_expected_sha256: String,
}

fn error(message: impl std::fmt::Display) -> String {
    format!("E_SSOT_CURRENT: {message}")
}

fn relative(base: &Path, reference: &str) -> Result<PathBuf, String> {
    let mut resolved = base.to_path_buf();
    for part in Path::new(reference).components() {
        match part {
            Component::Normal(name) => resolved.push(name),
            Component::CurDir => {}
            Component::ParentDir if resolved.pop() => {}
            _ => return Err(error("현행 참조가 저장소 범위를 벗어났습니다")),
        }
    }
    Ok(resolved)
}

fn read(root: &Path, path: &Path, output: Option<&Path>) -> Result<Vec<u8>, String> {
    let location = root.join(path);
    let real = location.canonicalize().map_err(|e| error(format!("{}: {e}", path.display())))?;
    if !real.starts_with(root) {
        return Err(error(format!("저장소 밖 참조: {}", path.display())));
    }
    reject_bundle_input_alias(&real, output)?;
    fs::read(&real).map_err(|e| error(format!("{}: {e}", path.display())))
}

fn pointer(root: &Path, label: &str, output: Option<&Path>) -> Result<Pointer, String> {
    let path = Path::new(label);
    let raw = read(root, path, output)?;
    let text = std::str::from_utf8(&raw).map_err(error)?;
    let field = |key: &str| {
        let prefix = format!("- {key}: ");
        let mut rows = text.lines().filter_map(|line| line.strip_prefix(&prefix));
        match (rows.next(), rows.next()) {
            (Some(value), None) if !value.trim().is_empty() => Ok(value.trim().to_owned()),
            _ => Err(error(format!("{label}의 {key} 항목이 없거나 중복됩니다"))),
        }
    };
    let parent = path.parent().expect("fixed relative CURRENT path");
    let target = |key| relative(parent, &field(key)?);
    Ok(Pointer {
        version: field("내부 current")?,
        status: field("status")?.split(" / ").next().unwrap_or_default().to_owned(),
        index: target("index")?,
        manifest: target("manifest")?,
        seal: target("seal")?,
        approval: target("actual approval")?,
        activation: target("activation")?,
    })
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(super) fn resolve(root: &Path, output: Option<&Path>) -> Result<(PathBuf, String), String> {
    let root = root.canonicalize().map_err(error)?;
    let first = pointer(&root, CURRENT[0], output)?;
    if first != pointer(&root, CURRENT[1], output)? {
        return Err(error("두 CURRENT의 권위 참조가 일치하지 않습니다"));
    }
    if first.status != LIVE || !is_version_like(&first.version) {
        return Err(error("Owner 승인 현행 판본이 아닙니다"));
    }
    let family = Path::new(FAMILY);
    let version = &first.version;
    if first.index != family.join(format!("SSOT_INDEX_{version}.md"))
        || first.manifest != family.join(format!("SSOT_ALL_MANIFEST_{version}.md"))
        || first.seal != family.join(format!("CURRENT_SHA256_{version}.md"))
    {
        return Err(error("현행의 색인·목록·봉인이 같은 판본을 가리키지 않습니다"));
    }
    let approve_raw = read(&root, &first.approval, output)?;
    let approve: Approval = serde_json::from_slice(&approve_raw).map_err(error)?;
    let activation: Activation =
        serde_json::from_slice(&read(&root, &first.activation, output)?).map_err(error)?;
    let fixture: Fixture =
        serde_json::from_slice(&read(&root, &family.join("fixture.json"), output)?).map_err(error)?;
    if [&approve.version, &activation.version, &activation.two_current_pointers, &fixture.version]
        .iter().any(|v| *v != version)
        || activation.status != LIVE
        || relative(Path::new(""), &activation.authority)? != first.approval
        || activation.approval_sha256 != sha(&approve_raw)
    {
        return Err(error("현행 판본·승인서·활성화 기록이 일치하지 않습니다"));
    }
    if relative(family, &fixture.manifest_relative)? != first.manifest
        || relative(family, &fixture.seal_relative)? != first.seal
        || [&approve.manifest_sha256, &approve.seal_sha256, &approve.aggregate_sha256]
            != [&fixture.manifest_sha256, &fixture.seal_sha256, &fixture.aggregate_expected_sha256]
        || [&activation.manifest_sha256, &activation.seal_sha256, &activation.aggregate_generated_sha256]
            != [&fixture.manifest_sha256, &fixture.seal_sha256, &fixture.aggregate_expected_sha256]
    {
        return Err(error("승인·활성화 기록과 현행 묶음의 해시가 일치하지 않습니다"));
    }
    let header = relative(family, &fixture.header_relative)?;
    if !header.starts_with(family) {
        return Err(error("현행 묶음의 머리말이 판본 디렉터리 밖에 있습니다"));
    }
    for (path, expected) in [
        (&first.manifest, &fixture.manifest_sha256),
        (&first.seal, &fixture.seal_sha256),
        (&header, &fixture.header_sha256),
    ] {
        if sha(&read(&root, path, output)?) != *expected {
            return Err(error(format!("현행 묶음의 원바이트가 달라졌습니다: {}", path.display())));
        }
    }
    Ok((root.join(family), first.version))
}
