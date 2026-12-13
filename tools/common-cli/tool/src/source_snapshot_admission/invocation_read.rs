//! RD-643 execution-local reader over an existing sealed entry capture.

use super::SourceCapture;
use ddonirang_core::bytes::ByteSequence;
use std::ops::Range;

/// One call's read authority. This reader does not allocate an admission ordinal.
pub(crate) struct SourceSnapshotRead<'capture> {
    entry: &'capture SourceCapture,
}

/// The caller cannot substitute a digest or a path for an admitted capture.
pub(crate) struct SourceSnapshotRef<'invocation, 'capture> {
    owner: &'invocation SourceSnapshotRead<'capture>,
}

/// Ranges bind a single invocation and snapshot, even when the slice is empty.
pub(crate) struct SourceByteRangeRef<'invocation, 'capture> {
    snapshot: SourceSnapshotRef<'invocation, 'capture>,
    bytes: Range<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReadFailure {
    DifferentInvocation,
    IndexOutsideCapture,
    RangeOutsideCapture,
}

impl<'capture> SourceSnapshotRead<'capture> {
    pub(crate) fn new(entry: &'capture SourceCapture) -> Self {
        Self { entry }
    }

    pub(crate) fn for_saved_entry(
        sources: &'capture crate::project_revision_envelope_supply::VerifiedSavedV25Sources,
    ) -> Self {
        Self::new(sources.entry_capture())
    }

    pub(crate) fn identity(&self) -> &[u8; 32] {
        self.entry.identity()
    }

    pub(crate) fn current(&self) -> SourceSnapshotRef<'_, 'capture> {
        SourceSnapshotRef { owner: self }
    }

    fn checked_bytes(&self, snapshot: &SourceSnapshotRef<'_, '_>) -> Result<&[u8], ReadFailure> {
        if !std::ptr::eq(self, snapshot.owner) {
            return Err(ReadFailure::DifferentInvocation);
        }
        Ok(self.entry.bytes())
    }

    pub(crate) fn bytes(&self, snapshot: &SourceSnapshotRef<'_, '_>) -> Result<ByteSequence, ReadFailure> {
        Ok(ByteSequence::new(self.checked_bytes(snapshot)?))
    }

    pub(crate) fn byte_length(&self, snapshot: &SourceSnapshotRef<'_, '_>) -> Result<usize, ReadFailure> {
        Ok(self.checked_bytes(snapshot)?.len())
    }

    pub(crate) fn byte_at(&self, snapshot: &SourceSnapshotRef<'_, '_>, index: i64) -> Result<u8, ReadFailure> {
        let bytes = self.checked_bytes(snapshot)?;
        usize::try_from(index).ok().and_then(|index| bytes.get(index).copied())
            .ok_or(ReadFailure::IndexOutsideCapture)
    }

    pub(crate) fn byte_range<'invocation>(
        &self,
        snapshot: SourceSnapshotRef<'invocation, 'capture>,
        start: i64,
        end: i64,
    ) -> Result<SourceByteRangeRef<'invocation, 'capture>, ReadFailure> {
        let bytes = self.checked_bytes(&snapshot)?;
        let start = usize::try_from(start).map_err(|_| ReadFailure::RangeOutsideCapture)?;
        let end = usize::try_from(end).map_err(|_| ReadFailure::RangeOutsideCapture)?;
        let range = start..end;
        bytes.get(range.clone()).ok_or(ReadFailure::RangeOutsideCapture)?;
        Ok(SourceByteRangeRef { snapshot, bytes: range })
    }

    pub(crate) fn range_bounds(&self, range: &SourceByteRangeRef<'_, '_>) -> Result<(usize, usize), ReadFailure> {
        self.checked_bytes(&range.snapshot)?;
        Ok((range.bytes.start, range.bytes.end))
    }

    pub(crate) fn range_bytes(&self, range: &SourceByteRangeRef<'_, '_>) -> Result<&[u8], ReadFailure> {
        let bytes = self.checked_bytes(&range.snapshot)?;
        bytes.get(range.bytes.clone()).ok_or(ReadFailure::RangeOutsideCapture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_snapshot_admission::{AdmissionOwner, EpochSupply};

    #[test]
    fn rd643_invocation_read_uses_raw_bytes_and_half_open_ranges() {
        let epoch = EpochSupply::for_declared_epoch(ddonirang_lang::SourceEpoch::V25);
        let mut admissions = AdmissionOwner::default();
        let source = "한🧪\r\n".as_bytes();
        let sealed = admissions.capture(&epoch, source).unwrap();
        let read = SourceSnapshotRead::new(&sealed);

        assert_eq!(read.bytes(&read.current()).unwrap().as_slice(), source);
        assert_eq!(read.byte_length(&read.current()), Ok(source.len()));
        for (index, byte) in source.iter().enumerate() {
            assert_eq!(read.byte_at(&read.current(), index as i64), Ok(*byte));
        }
        let partial_scalar = read.byte_range(read.current(), 1, 2).unwrap();
        assert_eq!(read.range_bytes(&partial_scalar).unwrap(), &source[1..2]);
        let end = source.len() as i64;
        let empty = read.byte_range(read.current(), end, end).unwrap();
        assert_eq!(read.range_bytes(&empty).unwrap(), b"");
        for index in [-1, end, i64::MAX] {
            assert_eq!(read.byte_at(&read.current(), index), Err(ReadFailure::IndexOutsideCapture));
        }
        for (start, finish) in [(-1, 0), (2, 1), (0, end + 1), (0, i64::MAX)] {
            assert_eq!(read.byte_range(read.current(), start, finish).err(), Some(ReadFailure::RangeOutsideCapture));
        }
        let next = admissions.capture(&epoch, source).unwrap();
        assert_eq!(next.ordinal(), sealed.ordinal() + 1);
        assert_ne!(next.identity(), sealed.identity());
    }

    #[test]
    fn rd643_invocation_read_rejects_reuse_even_for_the_same_capture() {
        let epoch = EpochSupply::for_declared_epoch(ddonirang_lang::SourceEpoch::V25);
        let sealed = AdmissionOwner::default().capture(&epoch, b"source").unwrap();
        let first = SourceSnapshotRead::new(&sealed);
        let second = SourceSnapshotRead::new(&sealed);
        assert_eq!(second.bytes(&first.current()), Err(ReadFailure::DifferentInvocation));
        let range = first.byte_range(first.current(), 1, 2).unwrap();
        assert_eq!(second.range_bytes(&range), Err(ReadFailure::DifferentInvocation));
    }
}
