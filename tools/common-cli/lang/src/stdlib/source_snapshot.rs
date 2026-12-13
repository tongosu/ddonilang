//! RD-643 shared source-snapshot provider binding.

use super::{FunctionSig, builtin_registry};

pub const SNAPSHOT_TYPE: &str = "SourceSnapshotRef";
pub const RANGE_TYPE: &str = "SourceByteRangeRef";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation { Current, Bytes, ByteLength, ByteAt, ByteRange }

pub struct Pin {
    pub name: &'static str,
    pub definition_scoped_identity: &'static str,
}

pub struct Export {
    pub signature: FunctionSig,
    pub definition_identity: &'static str,
    pub operation: Operation,
    pub pins: &'static [Pin],
}

macro_rules! export {
    ($name:ident, $op:ident, $id:literal, $ret:expr $(, $pin:literal => $pid:literal)*) => {
        Export {
            signature: FunctionSig { name: builtin_registry::$name, params: &[$($pin),*], ret: $ret },
            definition_identity: concat!("stdlib.source-snapshot.ddn-source-snapshot-v1.", $id, "@1"),
            operation: Operation::$op,
            pins: &[$(Pin {
                name: $pin,
                definition_scoped_identity: concat!("stdlib.source-snapshot.ddn-source-snapshot-v1.", $id, ".", $pid, "@1"),
            }),*],
        }
    }
}

pub const EXPORTS: &[Export] = &[
    export!(원문고정본_현재, Current, "current", SNAPSHOT_TYPE),
    export!(원문고정본_바이트들, Bytes, "bytes", "바이트열", "고정본" => "snapshot"),
    export!(원문고정본_바이트길이, ByteLength, "byte-length", "바른수", "고정본" => "snapshot"),
    export!(원문고정본_바이트, ByteAt, "byte-at", "바른수", "고정본" => "snapshot", "자리" => "index"),
    export!(원문고정본_바이트범위, ByteRange, "byte-range", RANGE_TYPE, "고정본" => "snapshot", "시작" => "start", "끝" => "end"),
];

pub fn resolve(name: &str) -> Option<&'static Export> {
    EXPORTS.iter().find(|export| export.signature.name == name)
}
