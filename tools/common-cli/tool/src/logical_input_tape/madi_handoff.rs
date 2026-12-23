use super::{LogicalMadiHandoff, PendingLogicalMadi};
use crate::ddn_runtime::LogicalMadiPause;
use sha2::{Digest, Sha256};

const LOGICAL_DOMAIN: &[u8] = b"ddn.logical-madi-handoff.v1\0";
pub(crate) const ORDINARY_DOMAIN: &[u8] = b"ddn.ordinary-madi-handoff.v1\0";
const ORDINARY_BOUNDARY_DOMAIN: &[u8] = b"ddn.ordinary-madi-boundary.v1\0";
const CAPSULE_LIMIT: usize = 2_000_000;
pub(crate) const ORDINARY_CAPSULE_LIMIT: usize = 268_435_456;
const PACKET_HEADER_BYTES: usize = 108;
pub(crate) const ORDINARY_PAYLOAD_LIMIT: usize = ORDINARY_CAPSULE_LIMIT - ORDINARY_DOMAIN.len() - PACKET_HEADER_BYTES - 32;
const INSTANCE_LIMIT: usize = 65_536;

// The issuing host keeps this witness apart from the packet. Browser callers
// receive an opaque owner, and cannot create a witness from supplied bytes.
pub(crate) struct LogicalMadiSeal([u8; 32]);

impl LogicalMadiSeal {
    /// Used only after the platform's archive protection authenticated the packet.
    pub(crate) fn for_authenticated_packet(packet: &[u8]) -> Self {
        Self(Sha256::digest(packet).into())
    }
    pub(crate) fn matches_packet(&self, packet: &[u8]) -> bool {
        <[u8; 32]>::from(Sha256::digest(packet)) == self.0
    }
}

fn invalid_packet() -> &'static str {
    "E_LOGICAL_INPUT_MADI_PACKET: 봉인한 마디 묶음을 읽을 수 없습니다"
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MadiPacketKind {
    Logical,
    Ordinary,
    OrdinaryBoundary,
}

impl MadiPacketKind {
    fn domain(&self) -> &'static [u8] {
        match self { Self::Logical => LOGICAL_DOMAIN, Self::Ordinary => ORDINARY_DOMAIN, Self::OrdinaryBoundary => ORDINARY_BOUNDARY_DOMAIN }
    }

    fn checked_packet_length(self, instance: usize, payload: usize) -> Result<usize, &'static str> {
        if instance == 0 || instance > INSTANCE_LIMIT || payload == 0 {
            return Err(invalid_packet());
        }
        let length = self.domain().len().checked_add(PACKET_HEADER_BYTES)
            .and_then(|n| n.checked_add(instance)).and_then(|n| n.checked_add(payload))
            .ok_or_else(invalid_packet)?;
        if self == Self::Ordinary {
            if length > ORDINARY_CAPSULE_LIMIT { return Err("E_LOGICAL_INPUT_MADI_PACKET: 이어가기 자료의 전체 크기 한도를 넘었습니다"); }
        } else if payload > CAPSULE_LIMIT {
            return Err(invalid_packet());
        }
        Ok(length)
    }

    fn packet_limit(self) -> usize {
        if self == Self::Ordinary { ORDINARY_CAPSULE_LIMIT }
        else { self.domain().len() + PACKET_HEADER_BYTES + INSTANCE_LIMIT + CAPSULE_LIMIT }
    }
}

pub(crate) struct MadiPacket {
    pub(crate) parent: [u8; 32],
    pub(crate) input: [u8; 32],
    pub(crate) instance: Vec<u8>,
    pub(crate) capsule: Vec<u8>,
    pub(crate) capsule_hash: [u8; 32],
    pub(crate) depth: u64,
}

impl MadiPacket {
    pub(crate) fn encode(&self, kind: MadiPacketKind) -> Result<(Vec<u8>, LogicalMadiSeal), &'static str> {
        Self::encode_parts(kind, &self.parent, &self.input, self.depth, &self.capsule_hash, &self.instance, &self.capsule)
    }

    pub(crate) fn encode_parts(kind: MadiPacketKind, parent: &[u8; 32], input: &[u8; 32], depth: u64,
        capsule_hash: &[u8; 32], instance: &[u8], capsule: &[u8]) -> Result<(Vec<u8>, LogicalMadiSeal), &'static str> {
        let length = kind.checked_packet_length(instance.len(), capsule.len())?;
        if <[u8; 32]>::from(Sha256::digest(capsule)) != *capsule_hash {
            return Err(invalid_packet());
        }
        let domain = kind.domain();
        let mut packet = Vec::new();
        packet.try_reserve_exact(length).map_err(|_| "E_LOGICAL_INPUT_MADI_PACKET: 이어가기 자료를 위한 메모리가 부족합니다")?;
        packet.extend_from_slice(domain);
        packet.extend_from_slice(parent);
        packet.extend_from_slice(input);
        packet.extend_from_slice(&depth.to_be_bytes());
        packet.extend_from_slice(capsule_hash);
        packet.extend_from_slice(&(instance.len() as u32).to_be_bytes());
        packet.extend_from_slice(instance);
        packet.extend_from_slice(capsule);
        let seal = LogicalMadiSeal::for_authenticated_packet(&packet);
        Ok((packet, seal))
    }

    pub(crate) fn decode(packet: &[u8], seal: &LogicalMadiSeal, kind: MadiPacketKind) -> Result<Self, &'static str> {
        let domain = kind.domain();
        if packet.len() > kind.packet_limit() {
            return Err(if kind == MadiPacketKind::Ordinary { "E_LOGICAL_INPUT_MADI_PACKET: 이어가기 자료의 전체 크기 한도를 넘었습니다" } else { invalid_packet() });
        }
        if <[u8; 32]>::from(Sha256::digest(packet)) != seal.0 { return Err(invalid_packet()); }
        let input = packet.strip_prefix(domain).ok_or_else(invalid_packet)?;
        let (parent, input) = input.split_first_chunk::<32>().ok_or_else(invalid_packet)?;
        let (digest, input) = input.split_first_chunk::<32>().ok_or_else(invalid_packet)?;
        let (depth, input) = input.split_first_chunk::<8>().ok_or_else(invalid_packet)?;
        let (capsule_hash, input) = input.split_first_chunk::<32>().ok_or_else(invalid_packet)?;
        let (size, input) = input.split_first_chunk::<4>().ok_or_else(invalid_packet)?;
        let size = u32::from_be_bytes(*size) as usize;
        if size == 0 || size > INSTANCE_LIMIT { return Err(invalid_packet()); }
        let (instance, capsule) = input.split_at_checked(size).ok_or_else(invalid_packet)?;
        if kind.checked_packet_length(size, capsule.len())? != packet.len()
            || <[u8; 32]>::from(Sha256::digest(capsule)) != *capsule_hash
        {
            return Err(invalid_packet());
        }
        let mut decoded_capsule = Vec::new();
        decoded_capsule.try_reserve_exact(capsule.len()).map_err(|_| "E_LOGICAL_INPUT_MADI_PACKET: 이어가기 자료를 위한 메모리가 부족합니다")?;
        decoded_capsule.extend_from_slice(capsule);
        Ok(Self { parent: *parent, input: *digest, instance: instance.to_vec(), capsule: decoded_capsule,
            capsule_hash: *capsule_hash, depth: u64::from_be_bytes(*depth) })
    }
}

impl LogicalMadiHandoff {
    pub(crate) fn into_packet(self) -> Result<(Vec<u8>, LogicalMadiSeal), &'static str> {
        let (capsule, capsule_hash, depth) = self.pending.pause.sealed_parts();
        let input = <[u8; 32]>::try_from(hex::decode(&self.pending.input_digest).map_err(|_| invalid_packet())?)
            .map_err(|_| invalid_packet())?;
        MadiPacket { parent: self.parent, input, instance: self.instance, capsule: capsule.to_vec(), capsule_hash, depth }
            .encode(MadiPacketKind::Logical)
    }

    #[cfg(windows)]
    pub(crate) fn from_native_archive(
        archive: &[u8], binding: &[u8; 32],
    ) -> Result<(usize, Self), &'static str> {
        let mut plaintext = crate::snapshot_v2_durable_transaction::native::transform_madi_archive(
            archive, false, binding,
        ).map_err(|_| invalid_packet())?;
        let result = (|| {
            let (index, packet) = plaintext.split_first_chunk::<8>().ok_or_else(invalid_packet)?;
            let index = usize::try_from(u64::from_be_bytes(*index)).map_err(|_| invalid_packet())?;
            // Only Windows-account authenticated plaintext can provide this seal.
            let seal = LogicalMadiSeal::for_authenticated_packet(packet);
            Self::from_verified_packet(packet, &seal).map(|handoff| (index, handoff))
        })();
        plaintext.fill(0);
        result
    }

    #[cfg(windows)]
    pub(crate) fn into_native_archive(
        self, index: usize, binding: &[u8; 32],
    ) -> Result<Vec<u8>, &'static str> {
        let (packet, _) = self.into_packet()?;
        let index = u64::try_from(index).map_err(|_| invalid_packet())?;
        let mut plaintext = index.to_be_bytes().to_vec();
        plaintext.extend(packet);
        let result = crate::snapshot_v2_durable_transaction::native::transform_madi_archive(
            &plaintext, true, binding,
        ).map_err(|_| invalid_packet());
        plaintext.fill(0);
        result
    }

    pub(crate) fn from_verified_packet(packet: &[u8], seal: &LogicalMadiSeal) -> Result<Self, &'static str> {
        let decoded = MadiPacket::decode(packet, seal, MadiPacketKind::Logical)?;
        Ok(Self {
            parent: decoded.parent,
            instance: decoded.instance,
            pending: PendingLogicalMadi {
                input_digest: hex::encode(decoded.input),
                pause: LogicalMadiPause::from_verified_handoff(decoded.capsule, decoded.capsule_hash, decoded.depth),
            },
        })
    }
}

#[cfg(test)]
mod ordinary_capsule_tests {
    use super::*;

    #[test]
    fn rd188_complete_packet_boundaries_include_framing() {
        let kind = MadiPacketKind::Ordinary;
        let maximum_payload = ORDINARY_PAYLOAD_LIMIT;
        assert_eq!(kind.checked_packet_length(32, maximum_payload - 1), Ok(ORDINARY_CAPSULE_LIMIT - 1));
        assert_eq!(kind.checked_packet_length(32, maximum_payload), Ok(ORDINARY_CAPSULE_LIMIT));
        assert!(kind.checked_packet_length(32, maximum_payload + 1).is_err());
        assert!(kind.checked_packet_length(32, usize::MAX).is_err());
        assert!(kind.checked_packet_length(32, ORDINARY_CAPSULE_LIMIT).is_err());
        assert!(MadiPacketKind::Logical.checked_packet_length(32, CAPSULE_LIMIT + 1).is_err());
        assert!(MadiPacketKind::OrdinaryBoundary.checked_packet_length(32, CAPSULE_LIMIT + 1).is_err());
    }
}
