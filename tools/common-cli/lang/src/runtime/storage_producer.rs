//! Execution-only source proof for compact numeric storage.
use crate::ast::NodeId;
use std::sync::Arc;

/// The declared type remains the language admission contract. A separate
/// source expression records the actual producer for a broad local binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StorageProducer {
    Source(NodeId),
    Success { success: NodeId },
    Result { definition: NodeId, write: NodeId, call: Option<NodeId>, value: Arc<StorageProducer> },
    BlockResult { block: NodeId, value: Arc<StorageProducer> },
    Sequence { sequence: NodeId, children: Vec<(usize, Arc<StorageProducer>)> },
    MappedSequence { call: NodeId, target: StorageFunctionTarget, children: Vec<Option<Arc<StorageProducer>>> },
    MappedMember { call: NodeId, target: StorageFunctionTarget, length: usize, index: usize, value: Option<Arc<StorageProducer>> },
    EditedSequence { base: Arc<StorageProducer>, tuple: bool, length: usize, edits: Vec<StorageSequenceEdit> },
    WriteSelection { write: NodeId, depth: usize, selector: StorageRead, target: Arc<StorageProducer> },
    Fields { fields: NodeId, children: Vec<(String, Arc<StorageProducer>)> },
    // A selection keeps just its actual entry. It can only be resolved
    // through a matching selector, never used as a complete collection.
    Map { source: NodeId, entries: Vec<StorageMapEntry>, selected_only: bool },
    Read { read: NodeId, selector: StorageRead, target: Arc<StorageProducer>, window: Option<(usize, usize)> },
}

/// The source-checked function value that actually produced a mapped list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum StorageFunctionTarget {
    Anonymous(NodeId),
    Named(NodeId),
}

/// A retained interval of an actual successful position write. Range writes
/// retain the replacement producer once per surviving interval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageSequenceEdit {
    pub write: NodeId,
    pub depth: usize,
    pub selector: StorageRead,
    pub start: usize,
    pub end: usize,
    pub value: Arc<StorageProducer>,
}

/// Retain the source of the surviving key and value independently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageMapEntry {
    pub canonical: String,
    pub call: NodeId,
    pub pair: usize,
    pub key: Option<Arc<StorageProducer>>,
    pub value: Option<Arc<StorageProducer>>,
    pub write: Option<(NodeId, usize)>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum StorageRead {
    Field(String),
    MapKey(String),
    Index(usize),
    Range { start: usize, end: usize },
}

// Keep the already issued scalar node encoding. Projected producers use a flat
// tree, so serialization and custody checks do not recurse with value depth.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum StorageProducerWire {
    Source(NodeId),
    Projection { nodes: Vec<StorageProofNode> },
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum StorageProofNode {
    Source { source: NodeId },
    Success { success: NodeId },
    Result { definition: NodeId, write: NodeId, call: Option<NodeId>, value: usize },
    BlockResult { block: NodeId, value: usize },
    Sequence { sequence: NodeId, children: Vec<(usize, usize)> },
    MappedSequence { call: NodeId, target: StorageFunctionTarget, children: Vec<Option<usize>> },
    MappedMember { call: NodeId, target: StorageFunctionTarget, length: usize, index: usize, value: Option<usize> },
    EditedSequence { base: usize, tuple: bool, length: usize, edits: Vec<StorageSequenceEditWire> },
    WriteSelection { write: NodeId, depth: usize, selector: StorageRead, target: usize },
    Fields { fields: NodeId, children: Vec<(String, usize)> },
    Map { source: NodeId, entries: Vec<StorageMapEntryWire>,
        #[serde(default)]
        selected_only: bool },
    Read { read: NodeId, selector: StorageRead, target: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<(usize, usize)> },
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StorageSequenceEditWire {
    write: NodeId, depth: usize, selector: StorageRead, start: usize, end: usize, value: usize,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StorageMapEntryWire {
    canonical: String,
    call: NodeId,
    pair: usize,
    key: Option<usize>,
    value: Option<usize>,
    write: Option<(NodeId, usize)>,
}

impl serde::Serialize for StorageProducer {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Self::Source(node) = self {
            return StorageProducerWire::Source(*node).serialize(serializer);
        }
        let mut queue = vec![self];
        let mut nodes = Vec::new();
        while nodes.len() < queue.len() {
            let node = match queue[nodes.len()] {
                Self::Source(source) => StorageProofNode::Source { source: *source },
                Self::Success { success } => StorageProofNode::Success { success: *success },
                Self::Sequence { sequence, children } => StorageProofNode::Sequence {
                    sequence: *sequence,
                    children: children.iter().map(|(slot, child)| {
                        let index = queue.len();
                        queue.push(child.as_ref());
                        (*slot, index)
                    }).collect(),
                },
                Self::MappedSequence { call, target, children } => StorageProofNode::MappedSequence {
                    call: *call, target: *target,
                    children: children.iter().map(|child| child.as_ref().map(|child| {
                        let index = queue.len();
                        queue.push(child.as_ref());
                        index
                    })).collect(),
                },
                Self::MappedMember { call, target, length, index, value } => {
                    let value = value.as_ref().map(|child| {
                        let node = queue.len();
                        queue.push(child.as_ref());
                        node
                    });
                    StorageProofNode::MappedMember { call: *call, target: *target, length: *length, index: *index, value }
                }
                Self::EditedSequence { base, tuple, length, edits } => {
                    let base_index = queue.len();
                    queue.push(base.as_ref());
                    // Split intervals from the same replacement share its
                    // payload in the sealed representation as well.
                    let mut values = std::collections::BTreeMap::new();
                    let edits = edits.iter().map(|edit| {
                        let index = *values.entry(Arc::as_ptr(&edit.value)).or_insert_with(|| {
                            let index = queue.len();
                            queue.push(edit.value.as_ref());
                            index
                        });
                        StorageSequenceEditWire { write: edit.write, depth: edit.depth, selector: edit.selector.clone(), start: edit.start, end: edit.end, value: index }
                    }).collect();
                    StorageProofNode::EditedSequence { base: base_index, tuple: *tuple, length: *length, edits }
                }
                Self::WriteSelection { write, depth, selector, target } => {
                    let index = queue.len();
                    queue.push(target.as_ref());
                    StorageProofNode::WriteSelection { write: *write, depth: *depth, selector: selector.clone(), target: index }
                }
                Self::BlockResult { block, value } => {
                    let index = queue.len();
                    queue.push(value.as_ref());
                    StorageProofNode::BlockResult { block: *block, value: index }
                }
                Self::Result { definition, write, call, value } => {
                    let index = queue.len();
                    queue.push(value.as_ref());
                    StorageProofNode::Result { definition: *definition, write: *write, call: *call, value: index }
                }
                Self::Read { read, selector, target, window } => {
                    let index = queue.len();
                    queue.push(target.as_ref());
                    StorageProofNode::Read { read: *read, selector: selector.clone(), target: index, window: *window }
                }
                Self::Map { source, entries, selected_only } => StorageProofNode::Map {
                    source: *source, selected_only: *selected_only,
                    entries: entries.iter().map(|entry| {
                        let key = entry.key.as_ref().map(|child| {
                            let index = queue.len(); queue.push(child.as_ref()); index
                        });
                        let value = entry.value.as_ref().map(|child| {
                            let index = queue.len(); queue.push(child.as_ref()); index
                        });
                        StorageMapEntryWire {
                            canonical: entry.canonical.clone(), call: entry.call, pair: entry.pair,
                            key, value,
                            write: entry.write,
                        }
                    }).collect(),
                },
                Self::Fields { fields, children } => StorageProofNode::Fields {
                    fields: *fields,
                    children: children.iter().map(|(name, child)| {
                        let index = queue.len();
                        queue.push(child.as_ref());
                        (name.clone(), index)
                    }).collect(),
                },
            };
            nodes.push(node);
        }
        StorageProducerWire::Projection { nodes }.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for StorageProducer {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let nodes = match StorageProducerWire::deserialize(deserializer)? {
            StorageProducerWire::Source(source) => return Ok(Self::Source(source)),
            StorageProducerWire::Projection { nodes } => nodes,
        };
        let invalid = || D::Error::custom("invalid storage producer tree");
        let mut next = 1;
        for node in &nodes {
            let indices: Vec<_> = match node {
                StorageProofNode::Sequence { children, .. } => children.iter().map(|(_, child)| *child).collect(),
                StorageProofNode::MappedSequence { children, .. } => children.iter().flatten().copied().collect(),
                StorageProofNode::MappedMember { value, .. } => value.iter().copied().collect(),
                StorageProofNode::Fields { children, .. } => children.iter().map(|(_, child)| *child).collect(),
                StorageProofNode::Map { entries, .. } => entries.iter().flat_map(|entry| entry.key.into_iter().chain(entry.value)).collect(),
                StorageProofNode::Read { target, .. } | StorageProofNode::WriteSelection { target, .. } => vec![*target],
                StorageProofNode::EditedSequence { base, edits, .. } => {
                    let mut seen = std::collections::BTreeSet::new();
                    std::iter::once(*base).chain(edits.iter().map(|edit| edit.value).filter(|value| seen.insert(*value))).collect()
                }
                StorageProofNode::Result { value, .. } | StorageProofNode::BlockResult { value, .. } => vec![*value],
                _ => Vec::new(),
            };
            for child in indices {
                if child != next { return Err(invalid()); }
                next += 1;
            }
        }
        if next != nodes.len() { return Err(invalid()); }
        let mut built: Vec<Option<Self>> = (0..nodes.len()).map(|_| None).collect();
        for (index, node) in nodes.into_iter().enumerate().rev() {
            let producer = match node {
                StorageProofNode::Source { source } => Self::Source(source),
                StorageProofNode::Success { success } => Self::Success { success },
                StorageProofNode::Sequence { sequence, children } => {
                    let mut proofs = Vec::with_capacity(children.len());
                    for (slot, child) in children {
                        if child <= index { return Err(invalid()); }
                        let child = built.get_mut(child).and_then(Option::take).ok_or_else(invalid)?;
                        proofs.push((slot, Arc::new(child)));
                    }
                    Self::Sequence { sequence, children: proofs }
                }
                StorageProofNode::MappedSequence { call, target, children } => {
                    let mut proofs = Vec::with_capacity(children.len());
                    for child in children {
                        let value = match child {
                            Some(child) => {
                                if child <= index { return Err(invalid()); }
                                Some(Arc::new(built.get_mut(child).and_then(Option::take).ok_or_else(invalid)?))
                            }
                            None => None,
                        };
                        proofs.push(value);
                    }
                    Self::MappedSequence { call, target, children: proofs }
                }
                StorageProofNode::MappedMember { call, target, length, index: member, value } => {
                    let value = match value {
                        Some(child) => {
                            if child <= index { return Err(invalid()); }
                            Some(Arc::new(built.get_mut(child).and_then(Option::take).ok_or_else(invalid)?))
                        }
                        None => None,
                    };
                    Self::MappedMember { call, target, length, index: member, value }
                }
                StorageProofNode::EditedSequence { base, tuple, length, edits } => {
                    if base <= index { return Err(invalid()); }
                    let base = Arc::new(built.get_mut(base).and_then(Option::take).ok_or_else(invalid)?);
                    let mut proofs = Vec::with_capacity(edits.len());
                    let mut values: std::collections::BTreeMap<usize, Arc<Self>> = std::collections::BTreeMap::new();
                    for edit in edits {
                        if edit.value <= index { return Err(invalid()); }
                        let value = if let Some(value) = values.get(&edit.value) { value.clone() } else {
                            let value = Arc::new(built.get_mut(edit.value).and_then(Option::take).ok_or_else(invalid)?);
                            values.insert(edit.value, value.clone());
                            value
                        };
                        proofs.push(StorageSequenceEdit { write: edit.write, depth: edit.depth, selector: edit.selector, start: edit.start, end: edit.end, value });
                    }
                    Self::EditedSequence { base, tuple, length, edits: proofs }
                }
                StorageProofNode::WriteSelection { write, depth, selector, target } => {
                    if target <= index { return Err(invalid()); }
                    let target = Arc::new(built.get_mut(target).and_then(Option::take).ok_or_else(invalid)?);
                    Self::WriteSelection { write, depth, selector, target }
                }
                StorageProofNode::BlockResult { block, value } => {
                    if value <= index { return Err(invalid()); }
                    let value = Arc::new(built.get_mut(value).and_then(Option::take).ok_or_else(invalid)?);
                    Self::BlockResult { block, value }
                }
                StorageProofNode::Result { definition, write, call, value } => {
                    if value <= index { return Err(invalid()); }
                    let value = built.get_mut(value).and_then(Option::take).ok_or_else(invalid)?;
                    Self::Result { definition, write, call, value: Arc::new(value) }
                }
                StorageProofNode::Read { read, selector, target, window } => {
                    if target <= index { return Err(invalid()); }
                    let target = built.get_mut(target).and_then(Option::take).ok_or_else(invalid)?;
                    Self::Read { read, selector, target: Arc::new(target), window }
                }
                StorageProofNode::Map { source, entries, selected_only } => {
                    let mut proofs = Vec::with_capacity(entries.len());
                    for entry in entries {
                        let mut child = |position: Option<usize>| -> Result<Option<Arc<Self>>, D::Error> {
                            let Some(position) = position else { return Ok(None); };
                            if position <= index { return Err(invalid()); }
                            Ok(Some(Arc::new(built.get_mut(position).and_then(Option::take).ok_or_else(invalid)?)))
                        };
                        let key = child(entry.key)?;
                        let value = child(entry.value)?;
                        proofs.push(StorageMapEntry { canonical: entry.canonical, call: entry.call,
                            pair: entry.pair, key, value, write: entry.write });
                    }
                    Self::Map { source, entries: proofs, selected_only }
                }
                StorageProofNode::Fields { fields, children } => {
                    let mut proofs = Vec::with_capacity(children.len());
                    for (name, child) in children {
                        if child <= index { return Err(invalid()); }
                        let child = built.get_mut(child).and_then(Option::take).ok_or_else(invalid)?;
                        proofs.push((name, Arc::new(child)));
                    }
                    Self::Fields { fields, children: proofs }
                }
            };
            built[index] = Some(producer);
        }
        let first = built.get_mut(0).and_then(Option::take).ok_or_else(invalid)?;
        if matches!(first, Self::Source(_)) || built.iter().any(Option::is_some) { return Err(invalid()); }
        Ok(first)
    }
}

impl Drop for StorageProducer {
    fn drop(&mut self) {
        let mut pending = Vec::new();
        self.drain_children(&mut pending);
        while let Some(child) = pending.pop() {
            if let Ok(mut node) = Arc::try_unwrap(child) {
                node.drain_children(&mut pending);
            }
        }
    }
}

impl StorageProducer {
    fn drain_children(&mut self, pending: &mut Vec<Arc<StorageProducer>>) {
        match self {
            Self::Sequence { children, .. } => pending.extend(std::mem::take(children).into_iter().map(|(_, child)| child)),
            Self::MappedSequence { children, .. } => pending.extend(std::mem::take(children).into_iter().flatten()),
            Self::MappedMember { value, .. } => pending.extend(value.take()),
            Self::Fields { children, .. } => pending.extend(std::mem::take(children).into_iter().map(|(_, child)| child)),
            Self::Map { entries, .. } => pending.extend(std::mem::take(entries).into_iter().flat_map(|entry| entry.key.into_iter().chain(entry.value))),
            Self::Result { value, .. } | Self::BlockResult { value, .. } => pending.push(std::mem::replace(value, Arc::new(Self::Source(0)))),
            Self::EditedSequence { base, edits, .. } => {
                pending.push(std::mem::replace(base, Arc::new(Self::Source(0))));
                pending.extend(std::mem::take(edits).into_iter().map(|edit| edit.value));
            }
            Self::Read { target, .. } | Self::WriteSelection { target, .. } => pending.push(std::mem::replace(target, Arc::new(Self::Source(0)))),
            _ => {}
        }
    }

    pub fn source(&self) -> NodeId {
        let mut source = self;
        while let Self::EditedSequence { base, .. } = source { source = base.as_ref(); }
        match source {
            Self::Result { write, call, .. } => call.unwrap_or(*write),
            Self::BlockResult { block, .. } => *block,
            Self::EditedSequence { .. } => unreachable!("edited source was resolved"),
            Self::WriteSelection { write, .. } => *write,
            Self::Map { source, .. } => *source,
            Self::MappedSequence { call, .. } | Self::MappedMember { call, .. } => *call,
            Self::Source(node) | Self::Success { success: node } | Self::Sequence { sequence: node, .. } | Self::Fields { fields: node, .. } | Self::Read { read: node, .. } => *node,
        }
    }
}

