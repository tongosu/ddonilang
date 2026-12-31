use ddonirang_core::InputSource;
const SNAPSHOT_MAGIC:&[u8;11]=b"DDN_SAM_V1\n";
const SNAPSHOT_SOURCE_EXT_MAGIC:&[u8;4]=b"ISRC";
const SNAPSHOT_SOURCE_EXT_VERSION:u8=1;
#[derive(Clone, Debug)]
pub struct NetEventV1 {
    pub sender: String,
    pub seq: u64,
    pub order_key: String,
    pub payload: String,
    pub source: InputSource,
}

#[derive(Clone, Debug)]
pub struct InputSnapshotV1 {
    pub madi: u64,
    pub held_mask: u16,
    pub pressed_mask: u16,
    pub released_mask: u16,
    pub rng_seed: u64,
    pub frame_source: InputSource,
    pub net_events: Vec<NetEventV1>,
}

pub fn encode_input_snapshot(snapshot: &InputSnapshotV1) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(SNAPSHOT_MAGIC);
    out.extend_from_slice(&snapshot.madi.to_le_bytes());
    out.extend_from_slice(&snapshot.held_mask.to_le_bytes());
    out.extend_from_slice(&snapshot.pressed_mask.to_le_bytes());
    out.extend_from_slice(&snapshot.released_mask.to_le_bytes());
    out.extend_from_slice(&snapshot.rng_seed.to_le_bytes());
    out.extend_from_slice(&(snapshot.net_events.len() as u32).to_le_bytes());
    for event in &snapshot.net_events {
        push_str(&mut out, &event.sender);
        out.extend_from_slice(&event.seq.to_le_bytes());
        push_str(&mut out, &event.order_key);
        push_str(&mut out, &event.payload);
    }
    out.extend_from_slice(SNAPSHOT_SOURCE_EXT_MAGIC);
    out.push(SNAPSHOT_SOURCE_EXT_VERSION);
    out.push(snapshot.frame_source.code_u8());
    out.extend_from_slice(&(snapshot.net_events.len() as u32).to_le_bytes());
    for event in &snapshot.net_events {
        out.push(event.source.code_u8());
    }
    out
}

pub fn decode_input_snapshot(bytes: &[u8]) -> Result<InputSnapshotV1, String> {
    let mut idx = 0usize;
    if bytes.len() < SNAPSHOT_MAGIC.len() {
        return Err("snapshot detbin 길이가 너무 짧습니다".to_string());
    }
    let magic = &bytes[..SNAPSHOT_MAGIC.len()];
    if magic != SNAPSHOT_MAGIC {
        return Err("snapshot detbin magic 불일치".to_string());
    }
    idx += SNAPSHOT_MAGIC.len();
    let madi = read_u64_slice(bytes, &mut idx)?;
    let held_mask = read_u16_slice(bytes, &mut idx)?;
    let pressed_mask = read_u16_slice(bytes, &mut idx)?;
    let released_mask = read_u16_slice(bytes, &mut idx)?;
    let rng_seed = read_u64_slice(bytes, &mut idx)?;
    let event_count = read_u32_slice(bytes, &mut idx)? as usize;
    let mut net_events = Vec::with_capacity(event_count);
    for _ in 0..event_count {
        let sender = read_str_slice(bytes, &mut idx)?;
        let seq = read_u64_slice(bytes, &mut idx)?;
        let order_key = read_str_slice(bytes, &mut idx)?;
        let payload = read_str_slice(bytes, &mut idx)?;
        net_events.push(NetEventV1 {
            sender,
            seq,
            order_key,
            payload,
            source: InputSource::Person,
        });
    }
    let mut frame_source = InputSource::Person;
    if idx < bytes.len() {
        if idx.saturating_add(SNAPSHOT_SOURCE_EXT_MAGIC.len() + 1 + 1 + 4) > bytes.len() {
            return Err("snapshot detbin source extension EOF".to_string());
        }
        if &bytes[idx..idx + SNAPSHOT_SOURCE_EXT_MAGIC.len()] != SNAPSHOT_SOURCE_EXT_MAGIC {
            return Err("snapshot detbin source extension magic 불일치".to_string());
        }
        idx += SNAPSHOT_SOURCE_EXT_MAGIC.len();
        let version = read_u8_slice(bytes, &mut idx)?;
        if version != SNAPSHOT_SOURCE_EXT_VERSION {
            return Err(format!(
                "snapshot detbin source extension version 불일치: {version}"
            ));
        }
        frame_source = decode_input_source(read_u8_slice(bytes, &mut idx)?)?;
        let source_count = read_u32_slice(bytes, &mut idx)? as usize;
        if source_count != net_events.len() {
            return Err("snapshot detbin source extension event count 불일치".to_string());
        }
        for event in &mut net_events {
            event.source = decode_input_source(read_u8_slice(bytes, &mut idx)?)?;
        }
    }
    if idx != bytes.len() {
        return Err("snapshot detbin에 여분 바이트가 있습니다".to_string());
    }
    Ok(InputSnapshotV1 {
        madi,
        held_mask,
        pressed_mask,
        released_mask,
        rng_seed,
        frame_source,
        net_events,
    })
}

fn push_str(out: &mut Vec<u8>, text: &str) {
    let bytes = text.as_bytes();
    let len = bytes.len() as u64;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(bytes);
}

fn read_u8_slice(bytes: &[u8], idx: &mut usize) -> Result<u8, String> {
    if *idx >= bytes.len() {
        return Err("snapshot detbin EOF".to_string());
    }
    let out = bytes[*idx];
    *idx += 1;
    Ok(out)
}

fn read_u16_slice(bytes: &[u8], idx: &mut usize) -> Result<u16, String> {
    let end = idx.saturating_add(2);
    if end > bytes.len() {
        return Err("snapshot detbin EOF".to_string());
    }
    let out = u16::from_le_bytes([bytes[*idx], bytes[*idx + 1]]);
    *idx = end;
    Ok(out)
}

fn read_u32_slice(bytes: &[u8], idx: &mut usize) -> Result<u32, String> {
    let end = idx.saturating_add(4);
    if end > bytes.len() {
        return Err("snapshot detbin EOF".to_string());
    }
    let out = u32::from_le_bytes([
        bytes[*idx],
        bytes[*idx + 1],
        bytes[*idx + 2],
        bytes[*idx + 3],
    ]);
    *idx = end;
    Ok(out)
}

fn read_u64_slice(bytes: &[u8], idx: &mut usize) -> Result<u64, String> {
    let end = idx.saturating_add(8);
    if end > bytes.len() {
        return Err("snapshot detbin EOF".to_string());
    }
    let out = u64::from_le_bytes([
        bytes[*idx],
        bytes[*idx + 1],
        bytes[*idx + 2],
        bytes[*idx + 3],
        bytes[*idx + 4],
        bytes[*idx + 5],
        bytes[*idx + 6],
        bytes[*idx + 7],
    ]);
    *idx = end;
    Ok(out)
}

fn read_str_slice(bytes: &[u8], idx: &mut usize) -> Result<String, String> {
    let len = read_u64_slice(bytes, idx)? as usize;
    let end = idx.saturating_add(len);
    if end > bytes.len() {
        return Err("snapshot detbin 문자열 EOF".to_string());
    }
    let text = std::str::from_utf8(&bytes[*idx..end])
        .map_err(|_| "snapshot detbin UTF-8 오류".to_string())?;
    *idx = end;
    Ok(text.to_string())
}

fn decode_input_source(value: u8) -> Result<InputSource, String> {
    InputSource::from_code_u8(value)
        .ok_or_else(|| format!("snapshot detbin input source 코드 오류: {value}"))
}
