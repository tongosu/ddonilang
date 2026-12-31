//! Read-only admission of the existing sealed geoul bundle and recorded input.
//! This module performs no evaluation or state-hash comparison and issues no completion proof.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path,PathBuf};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use crate::ssot_lineage::{validate_stored_product_lineage,StoredProductSsotLineage};
use crate::geoul_bundle::{audit_hash,GeoulBundleReader};
use crate::geoul_snapshot::{decode_input_snapshot,InputSnapshotV1};
#[derive(Clone, Debug, Deserialize, Serialize)]
struct GeoulFileSeal {
    path: String,
    size: u64,
    sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct GeoulBundleManifest {
    kind: String,
    #[serde(flatten)]
    lineage: StoredProductSsotLineage,
    det_tier: u32,
    trace_tier: u32,
    num_backend: u32,
    checkpoint_stride: u64,
    start_madi: u64,
    end_madi: u64,
    frame_count: u64,
    audit_size: u64,
    audit_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    entry_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entry_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    age_target_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    age_target_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seulgi_latency_madi: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seulgi_latency_drop_policy: Option<String>,
    audit_file: String,
    index_file: String,
    #[serde(default)]
    file_seals: Vec<GeoulFileSeal>,
    #[serde(default)]
    bundle_sha256: String,
}

fn build_file_seal(out_dir: &Path, relative: &str) -> Result<GeoulFileSeal, String> {
    let path = safe_bundle_path(out_dir, relative)?;
    let bytes = fs::read(&path).map_err(|e| format!("E_GEOUL_FILE_READ {} {e}", path.display()))?;
    Ok(GeoulFileSeal {
        path: relative.to_string(),
        size: bytes.len() as u64,
        sha256: sha256_prefixed(&bytes),
    })
}

fn geoul_manifest_sha256(manifest: &GeoulBundleManifest) -> Result<String, String> {
    let mut unsigned = manifest.clone();
    unsigned.bundle_sha256.clear();
    let bytes =
        serde_json::to_vec(&unsigned).map_err(|e| format!("E_GEOUL_MANIFEST_SEAL_JSON {e}"))?;
    Ok(sha256_prefixed(&bytes))
}

fn read_and_validate_manifest(out_dir: &Path) -> Result<GeoulBundleManifest, String> {
    let path = out_dir.join("manifest.detjson");
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("E_GEOUL_MANIFEST_READ {} {e}", path.display()))?;
    let manifest: GeoulBundleManifest = serde_json::from_str(&text)
        .map_err(|e| format!("E_GEOUL_MANIFEST_JSON {} {e}", path.display()))?;
    if manifest.kind != "geoul_bundle_v1" {
        return Err(format!(
            "E_GEOUL_MANIFEST_KIND 지원하지 않는 거울 묶음입니다: {}",
            manifest.kind
        ));
    }
    validate_stored_product_lineage(&manifest.lineage)?;
    if manifest.bundle_sha256.is_empty() {
        return Err("E_GEOUL_BUNDLE_SEAL_MISSING 거울 묶음 봉인이 없습니다.".to_string());
    }
    let actual_manifest_sha256 = geoul_manifest_sha256(&manifest)?;
    if manifest.bundle_sha256 != actual_manifest_sha256 {
        return Err(format!(
            "E_GEOUL_BUNDLE_SEAL_MISMATCH manifest={} 계산={}",
            manifest.bundle_sha256, actual_manifest_sha256
        ));
    }

    let mut previous = None;
    let mut sealed_paths = BTreeSet::new();
    for seal in &manifest.file_seals {
        if previous
            .as_deref()
            .is_some_and(|path: &str| path >= seal.path.as_str())
        {
            return Err(
                "E_GEOUL_FILE_SEAL_ORDER file_seals는 중복 없이 경로순이어야 합니다.".to_string(),
            );
        }
        previous = Some(seal.path.clone());
        let actual = build_file_seal(out_dir, &seal.path)?;
        if seal.size != actual.size || seal.sha256 != actual.sha256 {
            return Err(format!(
                "E_GEOUL_FILE_SEAL_MISMATCH file={} manifest_size={} actual_size={} manifest_hash={} actual_hash={}",
                seal.path, seal.size, actual.size, seal.sha256, actual.sha256
            ));
        }
        sealed_paths.insert(seal.path.clone());
    }
    for required in [&manifest.audit_file, &manifest.index_file] {
        if !sealed_paths.contains(required) {
            return Err(format!(
                "E_GEOUL_FILE_SEAL_MISSING 필수 파일 봉인이 없습니다: {}",
                required
            ));
        }
    }
    if let Some(entry_file) = manifest.entry_file.as_ref() {
        if !sealed_paths.contains(entry_file) {
            return Err(format!(
                "E_GEOUL_FILE_SEAL_MISSING entry 파일 봉인이 없습니다: {}",
                entry_file
            ));
        }
    }

    let checkpoint_dir = out_dir.join("checkpoints");
    if checkpoint_dir.exists() {
        for entry in
            fs::read_dir(&checkpoint_dir).map_err(|e| format!("E_GEOUL_CHECKPOINT_LIST {e}"))?
        {
            let entry = entry.map_err(|e| format!("E_GEOUL_CHECKPOINT_LIST {e}"))?;
            if entry
                .file_type()
                .map_err(|e| format!("E_GEOUL_CHECKPOINT_LIST {e}"))?
                .is_file()
            {
                let relative = format!("checkpoints/{}", entry.file_name().to_string_lossy());
                if !sealed_paths.contains(&relative) {
                    return Err(format!(
                        "E_GEOUL_FILE_SEAL_MISSING checkpoint 봉인이 없습니다: {}",
                        relative
                    ));
                }
            }
        }
    }

    let audit_path = safe_bundle_path(out_dir, &manifest.audit_file)?;
    let audit_size = fs::metadata(&audit_path)
        .map_err(|e| format!("E_GEOUL_AUDIT_META {} {e}", audit_path.display()))?
        .len();
    if audit_size != manifest.audit_size {
        return Err(format!(
            "E_GEOUL_AUDIT_SIZE_MISMATCH manifest={} actual={}",
            manifest.audit_size, audit_size
        ));
    }
    let actual_audit_hash = audit_hash(&audit_path)?;
    if manifest.audit_hash != actual_audit_hash {
        return Err(format!(
            "E_GEOUL_AUDIT_HASH_MISMATCH manifest={} actual={}",
            manifest.audit_hash, actual_audit_hash
        ));
    }
    match (&manifest.entry_file, &manifest.entry_hash) {
        (Some(entry_file), Some(entry_hash)) => {
            let entry_path = safe_bundle_path(out_dir, entry_file)?;
            let bytes = fs::read(&entry_path)
                .map_err(|e| format!("E_GEOUL_ENTRY_READ {} {e}", entry_path.display()))?;
            let actual = format!("blake3:{}", blake3::hash(&bytes).to_hex());
            if entry_hash != &actual {
                return Err(format!(
                    "E_GEOUL_ENTRY_HASH_MISMATCH manifest={} actual={}",
                    entry_hash, actual
                ));
            }
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err(
                "E_GEOUL_ENTRY_LINEAGE_INCOMPLETE entry_file과 entry_hash가 함께 있어야 합니다."
                    .to_string(),
            )
        }
        (None, None) => {}
    }
    Ok(manifest)
}

fn safe_bundle_path(out_dir: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty() || relative.contains('\\') {
        return Err(format!(
            "E_GEOUL_FILE_PATH_UNSAFE 안전하지 않은 묶음 경로입니다: {}",
            relative
        ));
    }
    let path = Path::new(relative);
    if path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(format!(
            "E_GEOUL_FILE_PATH_UNSAFE 안전하지 않은 묶음 경로입니다: {}",
            relative
        ));
    }
    Ok(out_dir.join(path))
}

fn sha256_prefixed(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("sha256:{:x}", hasher.finalize())
}

fn open_manifest_reader(
    out_dir: &Path, manifest: &GeoulBundleManifest,
) -> Result<GeoulBundleReader, String> {
    let reader = GeoulBundleReader::open_paths(
        &out_dir.join(&manifest.audit_file),
        &out_dir.join(&manifest.index_file),
    )?;
    if reader.frame_count() != manifest.frame_count {
        return Err(format!(
            "E_GEOUL_FRAME_COUNT_MISMATCH manifest={} index={}",
            manifest.frame_count,
            reader.frame_count(),
        ));
    }
    let header = reader.header();
    if header.det_tier != manifest.det_tier
        || header.trace_tier != manifest.trace_tier
        || header.num_backend != manifest.num_backend
    {
        return Err("E_GEOUL_HEADER_MANIFEST_MISMATCH audit header와 manifest가 다릅니다.".to_string());
    }
    Ok(reader)
}

pub(crate) fn open_sealed_geoul(out_dir: &Path) -> Result<GeoulBundleReader, String> {
    let manifest = read_and_validate_manifest(out_dir)?;
    open_manifest_reader(out_dir, &manifest)
}

pub(crate) fn sealed_geoul_audit_hash(out_dir: &Path) -> Result<String, String> {
    let manifest = read_and_validate_manifest(out_dir)?;
    open_manifest_reader(out_dir, &manifest)?;
    Ok(manifest.audit_hash)
}

pub(crate) fn open_sealed_geoul_for_output(
    out_dir: &Path, output: &Path,
) -> Result<GeoulBundleReader, String> {
    use crate::artifact_output::resolved_artifact_target_key;
    let manifest = read_and_validate_manifest(out_dir)?;
    let target = resolved_artifact_target_key(output)?;
    let manifest_file = out_dir.join("manifest.detjson");
    if target == resolved_artifact_target_key(&manifest_file)? {
        return Err(format!("E_GEOUL_OUTPUT_ALIAS {}", output.display()));
    }
    for seal in &manifest.file_seals {
        if target == resolved_artifact_target_key(&out_dir.join(&seal.path))? {
            return Err(format!("E_GEOUL_OUTPUT_ALIAS {}", output.display()));
        }
    }
    open_manifest_reader(out_dir, &manifest)
}

/// Shared Native reader for historical CLI commands and replay admission.
#[doc(hidden)]
pub struct SealedGeoulBundleReader {
    reader: GeoulBundleReader,
    lineage: StoredProductSsotLineage,
    entry_hash: Option<String>,
    input_files: Vec<PathBuf>,
}

impl SealedGeoulBundleReader {
    pub fn open(out_dir: &Path) -> Result<Self, String> {
        let manifest = read_and_validate_manifest(out_dir)?;
        let reader = open_manifest_reader(out_dir, &manifest)?;
        let input_files = std::iter::once(out_dir.join("manifest.detjson"))
            .chain(manifest.file_seals.iter().map(|seal| out_dir.join(&seal.path)))
            .collect();
        Ok(Self { reader, lineage: manifest.lineage, entry_hash: manifest.entry_hash, input_files })
    }

    pub fn header(&self) -> &crate::geoul_bundle::AuditHeader {
        self.reader.header()
    }

    pub fn frame_count(&self) -> u64 {
        self.reader.frame_count()
    }

    pub fn lineage(&self) -> &StoredProductSsotLineage {
        &self.lineage
    }

    pub fn validate_entry_source(&self, source: &[u8]) -> Result<(), String> {
        let expected = self.entry_hash.as_deref()
            .ok_or("E_GEOUL_ENTRY_HASH_MISSING manifest에 entry_hash가 없습니다.")?;
        let actual = format!("blake3:{}", blake3::hash(source).to_hex());
        if expected != actual {
            return Err(format!("E_GEOUL_ENTRY_HASH_MISMATCH manifest={} 입력={}", expected, actual));
        }
        Ok(())
    }

    pub fn read_frame_header(&mut self, madi: u64) -> Result<crate::geoul_bundle::AuditFrameHeader, String> {
        self.reader.read_frame_header(madi)
    }

    pub fn read_frame(&mut self, madi: u64) -> Result<crate::geoul_bundle::GeoulFrame, String> {
        self.reader.read_frame(madi)
    }
}

pub(crate) struct AdmittedReplayInput {
    reader: SealedGeoulBundleReader,
}

pub(crate) struct RecordedReplayFrame {
    pub snapshot: InputSnapshotV1,
    pub expected_hash: [u8;32],
    pub patch_blob: Option<Vec<u8>>,
}

impl AdmittedReplayInput {
    // The caller supplies the exact selected entry bytes, not an authority asserted by the bundle.
    pub(crate) fn open(out_dir:&Path, source:&[u8])->Result<Self,String> {
        let reader = SealedGeoulBundleReader::open(out_dir)?;
        reader.validate_entry_source(source)?;
        Ok(Self { reader })
    }
    pub(crate) fn header(&self)->&crate::geoul_bundle::AuditHeader{self.reader.header()}
    pub(crate) fn lineage(&self)->&StoredProductSsotLineage{self.reader.lineage()}
    pub(crate) fn frame_count(&self)->u64{self.reader.frame_count()}

    pub(crate) fn input_files(&self) -> &[PathBuf] {
        &self.reader.input_files
    }

    pub(crate) fn read_input_frame(&mut self,madi:u64)->Result<RecordedReplayFrame,String>{
        let frame=self.reader.read_frame(madi)?;
        if frame.header.madi!=madi{return Err(format!("E_REPLAY_FRAME_MADI_MISMATCH expected={} got={}",madi,frame.header.madi));}
        let snapshot=decode_input_snapshot(&frame.snapshot_detbin)?;
        if snapshot.madi!=madi{return Err(format!("E_REPLAY_SNAPSHOT_MADI_MISMATCH expected={} got={}",madi,snapshot.madi));}
        let patch_blob=if frame.header.patch_bytes>0{Some(frame.patch_blob)}else{None};
        Ok(RecordedReplayFrame{snapshot,expected_hash:frame.header.state_hash,patch_blob})
    }
}
#[cfg(test)]
#[path="replay_admission/tests.rs"]
mod tests;


// Seal the unchanged existing audit/index/checkpoint writer output with the
// already-admitted parent lineage, exactly as the original branch contract.
pub(crate) fn seal_written_branch(dir:&Path,lineage:&StoredProductSsotLineage)->Result<(),String>{
 seal_written_bundle(dir, lineage, false)
}

pub(crate) fn seal_written_project_recording(dir: &Path, lineage: &StoredProductSsotLineage) -> Result<(), String> {
    seal_written_bundle(dir, lineage, true)
}

pub(crate) fn publish_legacy_bundle(
    out_dir: &Path,
    draft: &str,
    lineage: &StoredProductSsotLineage,
) -> Result<(), String> {
    let mut manifest: GeoulBundleManifest =
        serde_json::from_str(draft).map_err(|e| format!("E_GEOUL_MANIFEST_JSON {e}"))?;
    manifest.lineage = lineage.clone();
    let mut paths = required_bundle_paths(&manifest);
    let checkpoint_dir = out_dir.join("checkpoints");
    if checkpoint_dir.exists() {
        for entry in
            fs::read_dir(&checkpoint_dir).map_err(|e| format!("E_GEOUL_CHECKPOINT_LIST {e}"))?
        {
            let entry = entry.map_err(|e| format!("E_GEOUL_CHECKPOINT_LIST {e}"))?;
            if entry
                .file_type()
                .map_err(|e| format!("E_GEOUL_CHECKPOINT_LIST {e}"))?
                .is_file()
            {
                paths.insert(format!(
                    "checkpoints/{}",
                    entry.file_name().to_string_lossy()
                ));
            }
        }
    }
    seal_bundle_files(out_dir, &mut manifest, paths)?;
    let mut manifest_text = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("E_GEOUL_MANIFEST_JSON {e}"))?;
    manifest_text.push('\n');
    fs::write(out_dir.join("manifest.detjson"), manifest_text)
        .map_err(|e| format!("E_GEOUL_MANIFEST_WRITE {e}"))
}

fn required_bundle_paths(manifest: &GeoulBundleManifest) -> BTreeSet<String> {
    let mut paths = BTreeSet::from([manifest.audit_file.clone(), manifest.index_file.clone()]);
    paths.extend(manifest.entry_file.iter().cloned());
    paths
}

fn seal_bundle_files(
    out_dir: &Path,
    manifest: &mut GeoulBundleManifest,
    paths: BTreeSet<String>,
) -> Result<(), String> {
    manifest.file_seals = paths
        .into_iter()
        .map(|path| build_file_seal(out_dir, &path))
        .collect::<Result<_, _>>()?;
    manifest.bundle_sha256 = geoul_manifest_sha256(manifest)?;
    Ok(())
}

fn seal_written_bundle(dir: &Path, lineage: &StoredProductSsotLineage, trailing_lf: bool) -> Result<(), String> {
 validate_stored_product_lineage(lineage)?;
 let path=dir.join("manifest.detjson");
 let text=fs::read_to_string(&path).map_err(|e|format!("E_GEOUL_MANIFEST_READ {} {e}",path.display()))?;
 let mut manifest:GeoulBundleManifest=serde_json::from_str(&text).map_err(|e|format!("E_GEOUL_MANIFEST_JSON {e}"))?;
 manifest.lineage=lineage.clone();
 let mut paths = required_bundle_paths(&manifest);
 let checkpoints=dir.join("checkpoints");
 for entry in fs::read_dir(&checkpoints).map_err(|e|format!("E_GEOUL_CHECKPOINT_READ {e}"))?{
  let entry=entry.map_err(|e|e.to_string())?;let path=entry.path();
  if path.is_file() && path.extension().is_some_and(|e|e=="detbin"){
   let name=entry.file_name().into_string().map_err(|_|"E_GEOUL_CHECKPOINT_PATH")?;
   paths.insert(format!("checkpoints/{name}"));
  }
 }
 seal_bundle_files(dir, &mut manifest, paths)?;
 let mut bytes = serde_json::to_vec_pretty(&manifest).map_err(|e|e.to_string())?;
 if trailing_lf { bytes.push(b'\n'); }
 fs::write(&path, bytes).map_err(|e|e.to_string())?;
 Ok(())
}
