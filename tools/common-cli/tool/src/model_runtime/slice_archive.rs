//! Private product custody for a paused model's solver and verification pass.
//! The host's existing archive protection supplies authentication. The model
//! still checks source, logical path, limits, engine, parent and solver cursor.
use super::*;
use crate::work_cost::StandardResourceLimitsV1;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, Write};

const ARCHIVE_DOMAIN: &str = "ddn.model-slice-archive.v1";
pub(super) const ARCHIVE_LIMIT: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModelArchiveBinding {
    domain: String,
    source_sha256: String,
    logical_path: String,
    source_profile: String,
    parent_state_hash: String,
    engine: JsonValue,
    pub(super) limits: StandardResourceLimitsV1,
    pub(super) source_bytes: u64,
}

impl ModelArchiveBinding {
    pub(crate) fn new(source: &str, path: &str, limits: StandardResourceLimitsV1) -> Result<Self, String> {
        Ok(Self {
            domain: ARCHIVE_DOMAIN.into(),
            source_sha256: hex::encode(Sha256::digest(source.as_bytes())),
            logical_path: crate::logical_source_path::for_evidence(path)?,
            source_profile: crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),
            parent_state_hash: empty_state_hash(),
            engine: json!(crate::reproduction_identity::engine()),
            limits,
            source_bytes: source.len() as u64,
        })
    }

    pub(crate) fn protection_binding(&self) -> Result<[u8; 32], String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        Ok(Sha256::digest(bytes).into())
    }
}

pub(super) type RawSampleWire = (u64, i64, Vec<i64>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum ModelArchivePhase { Preparation, Solver }


#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModelResumePacket {
    binding: ModelArchiveBinding,
    pub(super) pass: u8,
    pub(super) backend_id: String,
    pub(super) phase: ModelArchivePhase,
    pub(super) preparation: Option<preparation::PreparationSnapshot>,
    preparation_sha256: Option<[u8;32]>,
    pub(super) first_report: Option<JsonValue>,
    pub(super) checkpoint: Vec<u8>,
    pub(super) checkpoint_sha256: [u8; 32],
    pub(super) samples: Vec<RawSampleWire>,
}

#[derive(Serialize)]
struct ModelPacketRef<'a> {
    binding: &'a ModelArchiveBinding,
    pass: u8,
    backend_id: &'static str,
    phase: ModelArchivePhase,
    preparation: Option<&'a preparation::PreparationSnapshot>,
    preparation_sha256: Option<[u8;32]>,
    first_report: Option<&'a JsonValue>,
    checkpoint: &'a [u8],
    checkpoint_sha256: &'a [u8; 32],
    samples: &'a [RawSampleWire],
}

pub(crate) type ModelArchiveSlot = Rc<RefCell<Option<Result<Vec<u8>, String>>>>;

pub(super) struct ModelPassArchive<'a> {
    pub(super) binding: &'a ModelArchiveBinding,
    pub(super) slot: Option<&'a ModelArchiveSlot>,
    pub(super) pass: u8,
    pub(super) first_report: Option<&'a JsonValue>,
    pub(super) resume: Option<&'a ModelResumePacket>,
}

fn archive_error() -> String {
    "E_MODEL_WORK_SLICE_ARCHIVE: 모형 실행조각의 보호본·원문·실행 조건이 맞지 않습니다".into()
}

struct BoundedArchive(Vec<u8>);
impl Write for BoundedArchive {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > ARCHIVE_LIMIT.saturating_sub(self.0.len()) {
            return Err(io::Error::other("모형 실행조각이 보호본의 크기 한도를 넘었습니다"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

pub(super) fn bounded_json_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let mut writer = BoundedArchive(Vec::new());
    serde_json::to_writer(&mut writer, value).map_err(|error| format!("E_MODEL_WORK_SLICE_ARCHIVE_LIMIT: {error}"))?;
    Ok(writer.0)
}

impl ModelPassArchive<'_> {
    pub(super) fn capture(
        &self, checkpoint: &[u8], seal: &[u8; 32], raw_samples: &[(u64, Fixed64, Vec<Fixed64>)],
        prepared: Option<&Result<preparation::PreparationSnapshot,String>>,
    ) {
        let Some(slot) = self.slot else { return; };
        let encoded = self.encode_time_packet(checkpoint, seal, raw_samples, prepared);
        *slot.borrow_mut() = Some(encoded);
    }

    fn encode_time_packet(
        &self, checkpoint: &[u8], seal: &[u8; 32], raw_samples: &[(u64, Fixed64, Vec<Fixed64>)],
        prepared: Option<&Result<preparation::PreparationSnapshot,String>>,
    ) -> Result<Vec<u8>, String> {
        // Avoid duplicating a prefix already too large for the protected host
        // packet. Local polling can still continue that execution.
        let elements = raw_samples.iter().try_fold(0usize, |sum, (_, _, state)| {
            sum.checked_add(state.len()).and_then(|n| n.checked_add(2))
        }).ok_or_else(archive_error)?;
        if elements > ARCHIVE_LIMIT / 2 {
            return Err("E_MODEL_WORK_SLICE_ARCHIVE_LIMIT: 보호본의 크기 한도를 넘었습니다".into());
        }
        let samples = raw_samples.iter().map(|(step, time, state)| (
            *step, time.raw_i64(), state.iter().map(|value| value.raw_i64()).collect(),
        )).collect::<Vec<RawSampleWire>>();
        let prepared=prepared.ok_or_else(archive_error)?.as_ref().map_err(Clone::clone)?;
        self.encode_packet(time_model::BACKEND_ID, ModelArchivePhase::Solver, checkpoint, seal, &samples, Some(prepared))
    }

    pub(super) fn capture_time_projection(
        &self, checkpoint: impl FnOnce() -> Result<Vec<u8>, String>, raw_samples: &[(u64, Fixed64, Vec<Fixed64>)],
        prepared: Option<&Result<preparation::PreparationSnapshot,String>>,
    ) {
        let Some(slot) = self.slot else { return; };
        let encoded = checkpoint().and_then(|bytes| {
            let seal = Sha256::digest(&bytes).into();
            self.encode_time_packet(&bytes, &seal, raw_samples, prepared)
        });
        *slot.borrow_mut() = Some(encoded);
    }

    fn encode_packet(
        &self, backend_id: &'static str, phase: ModelArchivePhase, checkpoint: &[u8], seal: &[u8; 32],
        samples: &[RawSampleWire], preparation: Option<&preparation::PreparationSnapshot>,
    ) -> Result<Vec<u8>, String> {
        let preparation_sha256 = preparation.map(|state|state.fingerprint()).transpose()?;
        let packet = ModelPacketRef {
            binding: self.binding, pass: self.pass, backend_id, phase, preparation, preparation_sha256, first_report: self.first_report,
            checkpoint, checkpoint_sha256: seal, samples,
        };
        bounded_json_bytes(&packet)
    }

    pub(super) fn capture_exact(
        &self, checkpoint: impl FnOnce() -> Result<Vec<u8>, String>,
        prepared: Option<&Result<preparation::PreparationSnapshot, String>>,
    ) {
        let Some(slot) = self.slot else { return; };
        let encoded = (|| {
            let prepared = prepared.ok_or_else(archive_error)?.as_ref().map_err(Clone::clone)?;
            let bytes = checkpoint()?;
            let seal = Sha256::digest(&bytes).into();
            self.encode_packet(MODEL_BACKEND_ID, ModelArchivePhase::Solver, &bytes, &seal, &[], Some(prepared))
        })();
        *slot.borrow_mut() = Some(encoded);
    }

    pub(super) fn capture_preparation(
        &self, backend: &'static str, checkpoint: impl FnOnce() -> Result<Vec<u8>, String>,
        snapshot: impl FnOnce() -> Result<preparation::PreparationSnapshot, String>,
    ) {
        let Some(slot) = self.slot else { return; };
        let encoded = (|| {
            let state = snapshot()?;
            let bytes = checkpoint()?;
            let seal = Sha256::digest(&bytes).into();
            self.encode_packet(backend, ModelArchivePhase::Preparation, &bytes, &seal, &[], Some(&state))
        })();
        *slot.borrow_mut() = Some(encoded);
    }

    pub(super) fn clear(&self) {
        if let Some(slot) = self.slot { slot.borrow_mut().take(); }
    }
}

impl ModelResumePacket {
    /// The caller must first authenticate the packet through the existing host
    /// archive owner or its opaque one-use seal.
    pub(crate) fn decode_authenticated(packet: &[u8], binding: &ModelArchiveBinding) -> Result<Self, String> {
        if packet.is_empty() || packet.len() > ARCHIVE_LIMIT { return Err(archive_error()); }
        let value: Self = serde_json::from_slice(packet).map_err(|_| archive_error())?;
        if &value.binding != binding || value.pass > 1
            || (value.pass == 0) != value.first_report.is_none()
            || !matches!(value.backend_id.as_str(), MODEL_BACKEND_ID | time_model::BACKEND_ID)
            || ((value.backend_id == MODEL_BACKEND_ID || value.phase == ModelArchivePhase::Preparation) && !value.samples.is_empty())
            || value.preparation.is_none()
            || value.preparation.as_ref().map(|s|s.fingerprint()).transpose().map_err(|_|archive_error())? != value.preparation_sha256
            || <[u8; 32]>::from(Sha256::digest(&value.checkpoint)) != value.checkpoint_sha256 {
            return Err(archive_error());
        }
        if let Some(report) = &value.first_report {
            let receipt = &report["receipt"];
            let mut body = receipt.clone();
            let declared = body.as_object_mut().and_then(|o| o.remove("receipt_hash"));
            if declared != Some(json!(hash_json(&body)))
                || report["post_state_hash"] != json!(hash_json(&report["committed_state"]))
                || receipt["post_state_hash"] != report["post_state_hash"]
                || report["status"] != "completed" || report["backend_descriptor"]["backend_id"] != value.backend_id
                || receipt["runtime_build_identity"] != runtime_build_identity_json()
                || receipt["work_cost"]["cost_table"] != json!(crate::work_cost::WORK_COST_TABLE) {
                return Err(archive_error());
            }
        }
        Ok(value)
    }
}

pub(crate) fn take_archive(slot: &ModelArchiveSlot) -> Result<Vec<u8>, String> {
    let mut slot = slot.borrow_mut();
    match slot.as_mut() {
        Some(Ok(packet)) => Ok(std::mem::take(packet)),
        Some(Err(reason)) => Err(reason.clone()),
        None => Err("E_MODEL_WORK_SLICE_ARCHIVE: 멈춘 실행조각이 없습니다".into()),
    }
}
