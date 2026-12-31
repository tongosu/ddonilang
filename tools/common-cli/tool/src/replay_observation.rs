//! Recorded geoul input -> the existing common execution owner -> readonly comparison.
//! No evaluator, state restoration, saved-world grant, or unconditional verify success lives here.
use std::collections::BTreeMap;
use std::path::Path;
use serde_json::{json,Value};
use ddonirang_core::platform::{InputSnapshot,NetEvent,NuriWorld,ResourceValue};
use crate::geoul_snapshot::InputSnapshotV1;
use crate::replay_admission::AdmittedReplayInput;

pub(crate) fn recorded_input(s:&InputSnapshotV1)->(InputSnapshot,(u64,u64)){
 let keys=crate::input_tape::tape_mask_to_runtime_keys(s.held_mask);
 let edges=(crate::input_tape::tape_mask_to_runtime_keys(s.pressed_mask),crate::input_tape::tape_mask_to_runtime_keys(s.released_mask));
 (InputSnapshot{tick_id:s.madi,dt:crate::input_receipt::alpha_host_dt(),keys_pressed:keys,last_key_name:String::new(),pointer_x_i32:0,pointer_y_i32:0,ai_injections:Vec::new(),
  net_events:s.net_events.iter().map(|e|NetEvent{sender:e.sender.clone(),seq:e.seq,order_key:e.order_key.clone(),payload_detjson:e.payload.clone(),source:e.source}).collect(),frame_source:s.frame_source,rng_seed:s.rng_seed},edges)
}
fn input_key(key:&str)->bool{key.starts_with("샘.")||key.starts_with("입력상태.")}
fn legacy_integer_state(world:&NuriWorld)->Result<Vec<u8>,String>{
 legacy_numeric_state(world,false)
}
pub(crate) fn legacy_numeric_state(world:&NuriWorld,scalar:bool)->Result<Vec<u8>,String>{
 legacy_numeric_state_inner(world, scalar, false)
}
fn legacy_numeric_state_inner(world:&NuriWorld,scalar:bool,generated_output:bool)->Result<Vec<u8>,String>{
 let mut rows=BTreeMap::new();
 let mut insert=|key:String,canon:String|->Result<(),String>{
  if rows.insert(key.clone(),canon).is_some(){return Err(format!("E_REPLAY_HASH_RESOURCE_LANE 같은 이름의 저장 갈래가 겹칩니다: {key}"));}
  Ok(())
 };
 let number_text=|key:&str,raw:i64|->Result<String,String>{
  if scalar { Ok(crate::state_trace_wire::legacy_fixed64_state_text(raw)) }
  else if raw&0xffff_ffff==0 { Ok((raw>>32).to_string()) }
  else { Err(format!("E_REPLAY_HASH_SCALAR_DOMAIN 정수가 아닌 수의 옛 표시 계약은 미대조입니다: {key}")) }
 };
 for (key,value) in world.resource_value_entries(){
  if input_key(&key) || (generated_output && key=="output_log" && matches!(&value,ResourceValue::List(_))){continue;}
  let canon=match &value{
   ResourceValue::Fixed64(v)=>number_text(&key,v.raw_i64())?,
   value if scalar && !matches!(value, ResourceValue::None) => legacy_geoul_value_text(value)
       .ok_or_else(|| format!("E_REPLAY_HASH_VALUE_DOMAIN 옛 값 정본 대응 미공급: {key}"))?,
   _=>return Err(format!("E_REPLAY_HASH_VALUE_DOMAIN 옛 값 정본 대응 미공급: {key}")),
  };
  insert(key,canon)?;
 }
 for (key,v) in world.resource_fixed64_entries(){
  if !input_key(&key){ let canon=number_text(&key,v.raw_i64())?; insert(key,canon)?; }
 }
 for(key,_)in world.resource_json_entries().into_iter().chain(world.resource_handle_entries().into_iter().map(|(k,_)|(k,String::new()))){if !input_key(&key){return Err(format!("E_REPLAY_HASH_RESOURCE_DOMAIN 옛 값 대응 없는 저장 갈래: {key}"));}}
 Ok(crate::state_trace_wire::encode_state_canon_entries(rows.iter().map(|(k,v)|(k.as_str(),v.as_str()))))
}
pub(crate) fn legacy_cli_state_hash(world: &NuriWorld) -> Result<String, String> {
    legacy_numeric_state_inner(world, true, true)
        .map(|state| crate::state_trace_wire::blake3_wire_identity(&state))
}

pub(crate) fn legacy_cli_trace(world:&NuriWorld,source:&str,logs:&[String],seed:u64,madi:u64)->Result<String,String>{
 use crate::state_trace_wire::{blake3_wire_identity, encode_trace_output_bundle, TraceWireMeta, LEGACY_RUNTIME_SSOT_VERSION};
 let hash=legacy_cli_state_hash(world)?;
 let meta=TraceWireMeta{ssot_version:LEGACY_RUNTIME_SSOT_VERSION,seed,madi};
 Ok(blake3_wire_identity(&encode_trace_output_bundle(source,logs,&hash,&meta)))
}

pub(crate) fn observe_recorded_replay(dir:&Path,source:&str,path:&str)->Result<Value,String>{
 observe_recorded_replay_range(dir,source,path,None,None,false)
}
fn observe_recorded_replay_range(dir:&Path,source:&str,path:&str,until:Option<u64>,seek:Option<u64>,scalar:bool)->Result<Value,String>{
 let mut admitted=AdmittedReplayInput::open(dir,source.as_bytes())?;
 let count=usize::try_from(admitted.frame_count()).map_err(|_|"E_REPLAY_TICK_RANGE 저장 마디 수가 이 실행기의 범위를 넘었습니다")?;
 if count==0{return Err("E_REPLAY_EMPTY_LOG geoul 로그에 프레임이 없습니다".into());}
 let max_madi=admitted.frame_count()-1;
 let until_madi=until.unwrap_or(max_madi);
 if until_madi>max_madi{return Err(format!("E_REPLAY_UNTIL_RANGE until={} max={}",until_madi,max_madi));}
 let seek_madi=seek.unwrap_or(0);
 if seek_madi>until_madi{return Err(format!("E_REPLAY_SEEK_RANGE seek={} until={}",seek_madi,until_madi));}
 let mut frames=Vec::new();frames.try_reserve(count).map_err(|_|"E_REPLAY_INPUT_SIZE 저장 입력을 읽을 공간이 없습니다")?;
 for madi in 0..=until_madi{frames.push(admitted.read_input_frame(madi)?);}
 let(inputs,controls):(Vec<_>,Vec<_>)=frames.iter().map(|f|recorded_input(&f.snapshot)).unzip();let mut observed=Vec::new();
 let mut callback=|input:&InputSnapshot,world:&NuriWorld|->Result<(),String>{
  let i=usize::try_from(input.tick_id).map_err(|_|"E_REPLAY_FRAME_MADI_MISMATCH")?;let frame=frames.get(i).ok_or("E_REPLAY_FRAME_MADI_MISMATCH")?;
  let expected=format!("blake3:{}",hex::encode(frame.expected_hash));
  let (actual,equal,error)=match if scalar {legacy_numeric_state(world,true)}else{legacy_integer_state(world)}{Ok(bytes)=>{let actual=format!("blake3:{}",blake3::hash(&bytes).to_hex());let same=actual==expected;(Some(actual),Some(same),None)},Err(e)=>(None,None,Some(e))};
  observed.push(json!({"compared":input.tick_id>=seek_madi,"patch_hex":frame.patch_blob.as_ref().map(hex::encode),"madi":input.tick_id,"input":crate::input_receipt::snapshot_value(input),"stored_expected_hash":expected,"legacy_integer_state_hash":if scalar {None}else{actual.clone()},"legacy_integer_hash_equal":if scalar {None}else{equal},"legacy_state_hash":actual,"legacy_hash_equal":equal,"comparison_unavailable":error,"common_world_state_hash":crate::runtime_surface::current_state_hash(world),"actual_resources":crate::runtime_surface::serialize_world_resources(world)}));Ok(())
 };
 let summary=crate::runtime_surface::run_observed_replay_input(source,path,&inputs,&controls,&mut callback)?;
 let complete=observed.len()==frames.len()&&observed.iter().all(|r|r["legacy_hash_equal"].is_boolean());
 let all_equal=if complete{Some(observed.iter().all(|r|r["legacy_hash_equal"]==true))}else{None};
 let first_diverge=observed.iter().find(|r|r["legacy_hash_equal"]==false).map(|r|r["madi"].clone());
 Ok(json!({"kind":"common_recorded_replay_observation_internal","comparison_domain":if scalar {"existing DDN_STATE_V1 Fixed64, compatible units, string, boolean, list, set and map text; other value lanes reject comparison"}else{"existing DDN_STATE_V1, exact non-input integer resources only; other values reject comparison"},"full_legacy_verify_completed":false,"dt_supply":"existing alpha_host_dt; geoul V1 does not record dt","frames":observed,"qualified_comparison_complete":complete,"qualified_all_hashes_equal":all_equal,"first_qualified_diverge_madi":first_diverge,"common_summary":summary}))
}

pub(crate) fn verify_recorded_replay(dir:&Path,entry:Option<&Path>,until:Option<u64>,seek:Option<u64>)->Result<(String,Option<String>),String>{
 let entry_path=entry.map(Path::to_path_buf).unwrap_or_else(||dir.join("entry.ddn"));
 if !entry_path.exists(){return Err(format!("E_REPLAY_ENTRY_MISSING {}",entry_path.display()));}
 let source=std::fs::read_to_string(&entry_path).map_err(|e|format!("E_REPLAY_ENTRY_READ {} {}",entry_path.display(),e))?;
 let observed=observe_recorded_replay_range(dir,&source,&entry_path.to_string_lossy(),until,seek,true)?;
 let frames=observed["frames"].as_array().ok_or("E_REPLAY_OBSERVATION_MISSING")?;
 if frames.is_empty(){return Err("E_REPLAY_OBSERVATION_INCOMPLETE".into());}
 for row in frames.iter().filter(|r|r["compared"]==true){
  if let Some(error)=row["comparison_unavailable"].as_str(){return Err(error.to_string());}
  if row["legacy_hash_equal"]==false{
   let madi=row["madi"].as_u64().ok_or("E_REPLAY_FRAME_MADI_MISMATCH")?;
   let expected=row["stored_expected_hash"].as_str().ok_or("E_REPLAY_HASH_MISSING")?;
   let actual=row["legacy_state_hash"].as_str().ok_or("E_REPLAY_HASH_MISSING")?;
   let mut output=format!("verify_ok=false\nfirst_diverge_madi={}\nexpected_state_hash={}\nactual_state_hash={}\n",madi,expected,actual);
   if let Some(patch)=row["patch_hex"].as_str(){output.push_str(&format!("patch_hex={}\n",patch));}
   return Ok((output,Some(format!("E_REPLAY_MISMATCH madi={} expected={} actual={}",madi,expected,actual))));
  }
 }
 if frames.len()!=usize::try_from(until.unwrap_or_else(||frames.len() as u64-1)+1).map_err(|_|"E_REPLAY_TICK_RANGE")?{return Err("E_REPLAY_OBSERVATION_INCOMPLETE".into());}
 Ok(("verify_ok=true\nfirst_diverge_madi=null\n".into(),None))
}
pub(crate) fn run_verify(dir:&Path,entry:Option<&Path>,until:Option<u64>,seek:Option<u64>)->Result<(),String>{
 let(output,error)=verify_recorded_replay(dir,entry,until,seek)?;print!("{}",output);
 match error{Some(error)=>Err(error),None=>Ok(())}
}


pub(crate) fn run_geoul_query(
    dir: &Path, madi: u64, key: &str, entry: Option<&Path>,
) -> Result<(), String> {
    let mut observed = None;
    let key = observe_geoul_key(dir, key, madi, madi, entry, |_, value, world| {
        let encoded = legacy_numeric_state(world, true)?;
        let hash = crate::state_trace_wire::blake3_wire_identity(&encoded);
        observed = Some((value, hash));
        Ok(())
    })?;
    let (value, hash) = observed.ok_or("E_GEOUL_OBSERVATION_MISSING 해당 마디가 실행되지 않았습니다")?;
    println!("madi={madi}\nkey={key}\nvalue={value}\nstate_hash={hash}");
    Ok(())
}

pub(crate) fn run_geoul_backtrace(
    dir: &Path, key: &str, from: u64, to: u64, entry: Option<&Path>,
) -> Result<(), String> {
    if from > to {
        return Err(format!("E_GEOUL_RANGE from={from} to={to}"));
    }
    let mut changes = Vec::new();
    let key = observe_geoul_key(dir, key, from, to, entry, |madi, value, _| {
        if changes.last().is_none_or(|(_, previous)| previous != &value) {
            changes.push((madi, value));
        }
        Ok(())
    })?;
    println!("key={key}\nfrom={from}\nto={to}\nchange_count={}", changes.len());
    for (madi, value) in changes {
        println!("change_madi={madi} value={value}");
    }
    Ok(())
}

fn observe_geoul_key<'a>(
    dir: &Path, key: &'a str, from: u64, to: u64, entry: Option<&Path>,
    mut observe: impl FnMut(u64, String, &NuriWorld) -> Result<(), String>,
) -> Result<&'a str, String> {
    let entry_path = entry.map(Path::to_path_buf).unwrap_or_else(|| dir.join("entry.ddn"));
    if !entry_path.exists() {
        return Err(format!("E_GEOUL_ENTRY_MISSING {}", entry_path.display()));
    }
    let source = std::fs::read_to_string(&entry_path)
        .map_err(|err| format!("E_GEOUL_ENTRY_READ {} {err}", entry_path.display()))?;
    let mut admitted = AdmittedReplayInput::open(dir, source.as_bytes())?;
    let count = admitted.frame_count();
    if count == 0 {
        return Err("E_GEOUL_EMPTY_LOG geoul 로그에 프레임이 없습니다".into());
    }
    if to >= count {
        return Err(format!("E_GEOUL_RANGE until={to} max={}", count - 1));
    }
    let len = usize::try_from(to + 1).map_err(|_| "E_REPLAY_TICK_RANGE")?;
    let mut snapshots = Vec::new();
    snapshots.try_reserve_exact(len).map_err(|_| "E_REPLAY_INPUT_SIZE")?;
    for madi in 0..=to {
        snapshots.push(admitted.read_input_frame(madi)?.snapshot);
    }
    let key = key.trim();
    if key.is_empty() {
        return Err("E_GEOUL_KEY_EMPTY key가 비었습니다".into());
    }
    if key.starts_with("살림.") || key.starts_with("바탕.") {
        return Err("E_SALIM_REMOVED geoul key는 접두 없이 bare key만 허용합니다. 예: `점수`".into());
    }
    if key == "샘." {
        return Err("E_GEOUL_KEY_EMPTY 샘. 뒤가 비었습니다".into());
    }

    let (inputs, controls): (Vec<_>, Vec<_>) = snapshots.iter().map(recorded_input).unzip();
    let mut seen = 0;
    let mut callback = |input: &InputSnapshot, world: &NuriWorld| {
        if (from..=to).contains(&input.tick_id) {
            let snapshot = snapshots.get(input.tick_id as usize).ok_or("E_REPLAY_FRAME_MADI_MISMATCH")?;
            let value = observed_key_canon(world, snapshot, key)?;
            observe(input.tick_id, value, world)?;
            seen += 1;
        }
        Ok(())
    };
    crate::runtime_surface::run_observed_replay_input(
        &source, &entry_path.to_string_lossy(), &inputs, &controls, &mut callback,
    )?;
    if seen != to - from + 1 {
        return Err("E_GEOUL_OBSERVATION_MISSING 해당 마디가 실행되지 않았습니다".into());
    }
    Ok(key)
}

fn observed_key_canon(world: &NuriWorld, snapshot: &InputSnapshotV1, key: &str) -> Result<String, String> {
    use crate::geoul_snapshot::{project_snapshot_state, SnapshotStateValue};
    use crate::state_trace_wire::{escape_json_string_contents, legacy_fixed64_state_text};
    let quote = |text: &str| format!("\"{}\"", escape_json_string_contents(text));
    if input_key(key) {
        if let Some(entry) = project_snapshot_state(snapshot).into_iter().find(|entry| entry.key == key) {
            return Ok(match entry.value {
                SnapshotStateValue::Number(number) => number.to_string(),
                SnapshotStateValue::Text(text) => quote(&text),
            });
        }
    }
    let fixed = world.get_resource_fixed64(key);
    let value = world.get_resource_value(key);
    if (fixed.is_some() && value.is_some()) || world.get_resource_json(key).is_some()
        || world.get_resource_handle(key).is_some()
    {
        return Err(format!("E_GEOUL_QUERY_VALUE_DOMAIN 옛 값 정본 대응 미공급: {key}"));
    }
    match (fixed, value) {
        (Some(number), None) => Ok(legacy_fixed64_state_text(number.raw_i64())),
        (None, Some(value)) => legacy_geoul_value_text(&value)
            .ok_or_else(|| format!("E_GEOUL_QUERY_VALUE_DOMAIN 옛 값 정본 대응 미공급: {key}")),
        (None, None) => Ok("없음".into()),
        (Some(_), Some(_)) => Err(format!("E_GEOUL_QUERY_VALUE_DOMAIN 옛 값 정본 대응 미공급: {key}")),
    }
}

fn legacy_geoul_value_text(value: &ResourceValue) -> Option<String> {
    use crate::state_trace_wire::{escape_json_string_contents, legacy_fixed64_state_text};

    enum Part<'a> {
        Name(&'a str),
        Value(&'a ResourceValue),
        List(usize),
        Set(usize),
        Map(usize),
    }

    let mut pending = vec![Part::Value(value)];
    let mut rendered = Vec::<String>::new();
    while let Some(part) = pending.pop() {
        let text = match part {
            Part::Value(ResourceValue::None) => "없음".into(),
            Part::Value(ResourceValue::Bool(value)) =>
                if *value { "참".into() } else { "거짓".into() },
            Part::Value(ResourceValue::Fixed64(number)) =>
                legacy_fixed64_state_text(number.raw_i64()),
            Part::Value(ResourceValue::Unit(unit)) => {
                let [length, time, mass, angle, pixel, temperature, krw, usd, amount] = unit.dim.exponents();
                if amount != 0 {
                    return None;
                }
                let dimension = crate::state_trace_wire::legacy_unit_dimension_text(
                    [length, time, mass, angle, pixel, temperature, krw, usd].map(i32::from),
                );
                let mut text = legacy_fixed64_state_text(unit.value.raw_i64());
                if !dimension.is_empty() {
                    text.push('@');
                    text.push_str(&dimension);
                }
                text
            }
            Part::Value(ResourceValue::String(value)) =>
                format!("\"{}\"", escape_json_string_contents(value)),
            Part::Value(ResourceValue::List(items)) => {
                pending.push(Part::List(items.len()));
                pending.extend(items.iter().rev().map(Part::Value));
                continue;
            }
            Part::Value(ResourceValue::Set(items)) => {
                pending.push(Part::Set(items.len()));
                pending.extend(items.values().rev().map(Part::Value));
                continue;
            }
            // The historical evaluator kept such a 묶음 as a 짝맞춤.
            Part::Name(name) => format!("\"{}\"", escape_json_string_contents(name)),
            Part::Value(value @ ResourceValue::Record { fields, .. }) if value.is_untyped_pack() => {
                pending.push(Part::Map(fields.len()));
                for (name, value) in fields.iter().rev() {
                    pending.push(Part::Value(value));
                    pending.push(Part::Name(name));
                }
                continue;
            }
            Part::Value(ResourceValue::Map(entries)) => {
                pending.push(Part::Map(entries.len()));
                for entry in entries.values().rev() {
                    pending.push(Part::Value(&entry.value));
                    pending.push(Part::Value(&entry.key));
                }
                continue;
            }
            Part::Value(_) => return None,
            Part::List(count) => {
                let items = rendered.split_off(rendered.len() - count);
                format!("차림[{}]", items.join(", "))
            }
            Part::Set(count) => {
                let mut items = rendered.split_off(rendered.len() - count);
                items.sort_unstable();
                if items.windows(2).any(|pair| pair[0] == pair[1]) {
                    return None;
                }
                format!("모음{{{}}}", items.join(", "))
            }
            Part::Map(count) => {
                let items = rendered.split_off(rendered.len() - 2 * count);
                // The historical evaluator orders entries by its rendered key.
                let mut entries: Vec<_> = items.chunks_exact(2).collect();
                entries.sort_unstable_by(|a, b| a[0].cmp(&b[0]));
                if entries.windows(2).any(|pair| pair[0][0] == pair[1][0]) {
                    return None;
                }
                let pairs: Vec<_> = entries.iter()
                    .map(|entry| format!("{}=>{}", entry[0], entry[1]))
                    .collect();
                format!("짝맞춤{{{}}}", pairs.join(", "))
            }
        };
        rendered.push(text);
    }
    rendered.pop()
}

#[cfg(test)]
#[path="replay_observation/tests.rs"]mod tests;
