//! Document input integrity, not SSOT activation, language admission or a token.
//! Both existing prompt frontdoors use the same bytes/container checks.
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

const FILE_LIMIT: u64 = 128 * 1024 * 1024;
const TOTAL_LIMIT: usize = 256 * 1024 * 1024;
fn fail(reason: impl std::fmt::Display) -> String { format!("E_SSOT_INPUT: {reason}") }
fn hash(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
fn valid_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn check_hash(bytes: &[u8], expected: &str, name: &str) -> Result<(), String> {
    if !valid_hash(expected) || hash(bytes) != expected { return Err(fail(format!("HASH_MISMATCH: {name}"))); }
    Ok(())
}
fn relative(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains(['\\', ':']) || name.chars().any(char::is_control)
        || name.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
        return Err(fail(format!("UNSAFE_PATH: {name}")));
    }
    Ok(())
}
fn version_ok(version: &str) -> bool {
    let Some(body) = version.strip_prefix('v') else { return false; };
    body.split('.').count() >= 2 && body.split('.').all(|p| !p.is_empty() && p.bytes().all(|c|c.is_ascii_digit()))
}
fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)] {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))] { metadata.file_type().is_symlink() }
}
enum Container {
    Directory { root: PathBuf, output: Option<PathBuf> },
    Archive(ZipArchive<File>, HashMap<String, usize>),
}
impl Container {
    fn open(path: &Path, zip: bool, output: Option<&Path>) -> Result<Self, String> {
        if !zip {
            return Ok(Self::Directory {
                root: path.canonicalize().map_err(fail)?,
                output: output.map(Path::to_path_buf),
            });
        }
        let mut archive = ZipArchive::new(File::open(path).map_err(fail)?).map_err(fail)?;
        if archive.len() > 4096 { return Err(fail("ENTRY_LIMIT")); }
        let mut indices = HashMap::new(); let mut names = HashSet::new();
        for index in 0..archive.len() {
            let entry = archive.by_index(index).map_err(fail)?;
            let name = std::str::from_utf8(entry.name_raw()).map_err(fail)?.to_owned();
            relative(name.strip_suffix('/').unwrap_or(&name))?;
            if !names.insert(name.to_lowercase()) { return Err(fail(format!("DUPLICATE_ENTRY: {name}"))); }
            if entry.unix_mode().is_some_and(|m|m & 0o170000 == 0o120000) { return Err(fail("LINK_ENTRY")); }
            if !entry.is_dir() { indices.insert(name, index); }
        }
        Ok(Self::Archive(archive, indices))
    }
    fn optional(&mut self, name: &str) -> Result<Option<Vec<u8>>, String> {
        relative(name)?;
        match self {
            Self::Directory { root, output } => {
                let mut path = root.clone();
                for part in name.split('/') {
                    path.push(part);
                    let metadata = match fs::symlink_metadata(&path) {
                        Ok(value) => value,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                        Err(e) => return Err(fail(e)),
                    };
                    if is_link(&metadata) { return Err(fail("LINK_PATH")); }
                }
                if !path.canonicalize().map_err(fail)?.starts_with(&*root) { return Err(fail("PATH_OUTSIDE_ROOT")); }
                let metadata = fs::metadata(&path).map_err(fail)?;
                if !metadata.is_file() || metadata.len() > FILE_LIMIT { return Err(fail("FILE_LIMIT_OR_NOT_FILE")); }
                super::reject_bundle_input_alias(&path, output.as_deref())?;
                let bytes = fs::read(path).map_err(fail)?;
                if bytes.len() as u64 > FILE_LIMIT { return Err(fail("FILE_LIMIT")); }
                Ok(Some(bytes))
            }
            Self::Archive(archive, indices) => {
                let Some(index) = indices.get(name) else { return Ok(None); };
                let entry = archive.by_index(*index).map_err(fail)?;
                if entry.size() > FILE_LIMIT { return Err(fail("FILE_LIMIT")); }
                let mut bytes = Vec::new();
                entry.take(FILE_LIMIT + 1).read_to_end(&mut bytes).map_err(fail)?;
                if bytes.len() as u64 > FILE_LIMIT { return Err(fail("FILE_LIMIT")); }
                Ok(Some(bytes))
            }
        }
    }
    fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        self.optional(name)?.ok_or_else(||fail(format!("MISSING_ENTRY: {name}")))
    }
}
#[derive(Deserialize)]
struct Input {
    version: String,
    family_relative: String,
    manifest_relative: String,
    manifest_sha256: String,
    seal_relative: String,
    seal_sha256: String,
    header_relative: String,
    header_sha256: String,
    aggregate_expected_bytes: usize,
    aggregate_expected_sha256: String,
    // repository/scope/status are deliberately not filesystem or authority inputs.
}
fn input(container: &mut Container) -> Result<Option<Input>, String> {
    let Some(raw) = container.optional("fixture.json")? else { return Ok(None); };
    let value: Input = serde_json::from_slice(&raw).map_err(fail)?;
    if !version_ok(&value.version) { return Err(fail("VERSION_INVALID")); }
    Ok(Some(value))
}
pub(super) fn fixture_version(path: &Path, zip: bool) -> Result<Option<String>, String> {
    input(&mut Container::open(path, zip, None)?).map(|v|v.map(|v|v.version))
}
fn join(family: &str, name: &str) -> Result<String, String> {
    relative(name)?;
    if family == "." { return Ok(name.into()); }
    relative(family)?;
    Ok(format!("{family}/{name}"))
}
fn text(bytes: &[u8]) -> Result<&str, String> { std::str::from_utf8(bytes).map_err(fail) }
fn manifest(raw: &[u8], version: &str) -> Result<(Vec<(String,String)>, String), String> {
    let source = text(raw)?;
    if source.lines().next() != Some(format!("# SSOT_ALL_MANIFEST_{version}").as_str()) { return Err(fail("MANIFEST_VERSION")); }
    let mut rows = Vec::new(); let mut seen = HashSet::new(); let mut aggregate = None;
    for line in source.lines() {
        if let Some(value) = line.strip_prefix("AGGREGATE_SHA256: ") {
            if aggregate.replace(value.to_owned()).is_some() || !valid_hash(value) { return Err(fail("AGGREGATE_HASH_FIELD")); }
        }
        let columns = line.split('|').map(str::trim).collect::<Vec<_>>();
        if columns.len() == 5 && columns[0].is_empty() && columns[4].is_empty()
            && !columns[1].is_empty() && columns[1].bytes().all(|b|b.is_ascii_digit()) {
            let ordinal = columns[1].parse::<usize>().map_err(fail)?;
            let name = columns[2]; relative(name)?;
            if ordinal != rows.len()+1 || !seen.insert(name.to_lowercase()) { return Err(fail("MANIFEST_ORDINAL_OR_DUPLICATE")); }
            if !name.ends_with(&format!("_{version}.md")) || name.contains("SSOT_ALL_") { return Err(fail("MIXED_MEMBER_VERSION_OR_SELF_INCLUDE")); }
            if !valid_hash(columns[3]) { return Err(fail("MEMBER_HASH_FIELD")); }
            rows.push((name.into(), columns[3].into()));
        }
    }
    if rows.is_empty() { return Err(fail("EMPTY_MANIFEST")); }
    Ok((rows,aggregate.ok_or_else(||fail("MISSING_AGGREGATE_HASH"))?))
}
fn seal(raw: &[u8], version: &str) -> Result<HashMap<String,(usize,String)>, String> {
    let source = text(raw)?;
    if source.lines().next() != Some(format!("# CURRENT_SHA256_{version}").as_str()) { return Err(fail("SEAL_VERSION")); }
    let mut rows = HashMap::new();
    for line in source.lines() {
        let columns = line.split('|').map(str::trim).collect::<Vec<_>>();
        if columns.len()!=5 || !columns[1].starts_with('`') { continue; }
        let unquote = |value:&str|value.strip_prefix('`').and_then(|v|v.strip_suffix('`')).map(str::to_owned);
        let name = unquote(columns[1]).ok_or_else(||fail("SEAL_PATH"))?;relative(&name)?;
        let size=columns[2].parse::<usize>().map_err(fail)?;
        let hash=unquote(columns[3]).filter(|v|valid_hash(v)).ok_or_else(||fail("SEAL_HASH"))?;
        if rows.insert(name,(size,hash)).is_some() { return Err(fail("SEAL_DUPLICATE")); }
    }
    Ok(rows)
}
fn sealed(raw: &[u8], path: &str, expected: &str, rows:&HashMap<String,(usize,String)>) -> Result<(),String> {
    check_hash(raw,expected,path)?;
    if rows.get(path) != Some(&(raw.len(),expected.to_owned())) { return Err(fail(format!("SEAL_ROW_MISMATCH: {path}"))); }
    Ok(())
}
pub(super) fn generated_full(
    path: &Path, zip: bool, version: &str, output: Option<&Path>,
) -> Result<Option<Vec<u8>>, String> {
    let mut container=Container::open(path,zip,output)?;
    let Some(input)=input(&mut container)? else { return Ok(None); };
    if input.version!=version { return Err(fail("INPUT_VERSION_MISMATCH")); }
    if input.manifest_relative.rsplit('/').next()!=Some(format!("SSOT_ALL_MANIFEST_{version}.md").as_str())
        || input.seal_relative.rsplit('/').next()!=Some(format!("CURRENT_SHA256_{version}.md").as_str()) {
        return Err(fail("METADATA_FILENAME_VERSION"));
    }
    let manifest_raw=container.read(&input.manifest_relative)?;
    let seal_raw=container.read(&input.seal_relative)?;
    let header=container.read(&input.header_relative)?;
    check_hash(&manifest_raw,&input.manifest_sha256,&input.manifest_relative)?;
    check_hash(&seal_raw,&input.seal_sha256,&input.seal_relative)?;
    check_hash(&header,&input.header_sha256,&input.header_relative)?;
    let (members,expected)=manifest(&manifest_raw,version)?;
    if expected!=input.aggregate_expected_sha256 { return Err(fail("AGGREGATE_EXPECTATION_MISMATCH")); }
    let rows=seal(&seal_raw,version)?;
    sealed(&manifest_raw,&input.manifest_relative,&input.manifest_sha256,&rows)?;
    sealed(&header,&input.header_relative,&input.header_sha256,&rows)?;
    if !header.starts_with(format!("# SSOT_ALL_{version}\n").as_bytes())
        && !header.starts_with(format!("# SSOT_ALL_{version}\r\n").as_bytes()) { return Err(fail("HEADER_VERSION")); }
    if text(&header)?.contains("<!-- FILE ") { return Err(fail("HEADER_SECTION")); }
    let mut raw_members=Vec::new(); let mut aggregate=header.clone();
    for (index,(name,expected)) in members.iter().enumerate() {
        let relative=join(&input.family_relative,name)?;
        let raw=container.read(&relative)?;
        sealed(&raw,&relative,expected,&rows)?;
        let marker=format!("<!-- FILE {}: {} -->\n",index+1,name);
        if aggregate.len().saturating_add(marker.len()).saturating_add(raw.len()).saturating_add(20)>TOTAL_LIMIT { return Err(fail("AGGREGATE_LIMIT")); }
        aggregate.extend_from_slice(marker.as_bytes());aggregate.extend_from_slice(&raw);aggregate.extend_from_slice(b"\n<!-- END_FILE -->\n\n");
        raw_members.push(raw);
    }
    check_hash(&aggregate,&input.aggregate_expected_sha256,"aggregate raw")?;
    if aggregate.len()!=input.aggregate_expected_bytes { return Err(fail("AGGREGATE_BYTES_MISMATCH")); }
    // Only after all raw integrity checks: validate each member's encoding.
    // A member-leading BOM is otherwise hidden inside the combined document.
    transport("header",&header)?;
    for raw in &raw_members { transport("member",raw)?; }
    Ok(Some(aggregate))
}
pub(super) fn transport(name:&str, raw:&[u8]) -> Result<Vec<u8>,String> {
    let source=text(raw)?;
    if source.starts_with('\u{feff}') { return Err(fail(format!("BOM: {name}"))); }
    let normalized=source.replace("\r\n","\n");
    if normalized.contains('\r') { return Err(fail(format!("BARE_CR: {name}"))); }
    Ok(normalized.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn w30_transport_keeps_raw_and_text_hashes_separate() {
        let raw="한글\r\n".as_bytes();
        assert_ne!(hash(raw),hash("한글\n".as_bytes()));
        assert_eq!(transport("x",raw).unwrap(),"한글\n".as_bytes());
        assert!(transport("x",b"a\rb").unwrap_err().contains("BARE_CR"));
        assert!(transport("x",b"\xef\xbb\xbfhello").unwrap_err().contains("BOM"));
    }
    #[test] fn w30_paths_cannot_escape_selected_container() {
        for p in ["../x","/x","C:/x","a//b","a/./b","a\\b"] {assert!(relative(p).is_err(),"{p}");}
        assert!(join("..","x").is_err());
        assert_eq!(join(".","fixture/header.raw").unwrap(),"fixture/header.raw");
    }
    #[test] fn w30_manifest_order_and_version_are_checked() {
        let h="0".repeat(64);
        let base=format!("# SSOT_ALL_MANIFEST_v25.156.0\nAGGREGATE_SHA256: {h}\n");
        assert!(manifest(format!("{base}| 2 | X_v25.156.0.md | {h} |\n").as_bytes(),"v25.156.0").unwrap_err().contains("ORDINAL"));
        assert!(manifest(format!("{base}| 1 | X_v25.155.0.md | {h} |\n").as_bytes(),"v25.156.0").unwrap_err().contains("MIXED_MEMBER"));
    }
}
