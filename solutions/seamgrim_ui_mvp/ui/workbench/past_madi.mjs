// Ordinary authored WASM only. No write to the parent, storage or external host.
const byteCount = text => new TextEncoder().encode(text).length;
const same = (a,b) => JSON.stringify(a) === JSON.stringify(b);
function requireHistory(ok, message) {
  if (!ok) throw new Error('E_PAST_MADI: ' + message);
}

function fixedInput(input) {
  requireHistory(input?.input_encoding === 'ddn.input_snapshot.exact_u64_text.v2' &&
    input.frame_source_code === 0 && input.ai_injections?.length === 0 && input.net_events?.length === 0 &&
    typeof input.dt === 'string' && /^[0-9]+(?:[.][0-9]{1,32})?$/.test(input.dt),
    '\uae30\ub85d\ub41c \uc0ac\ub78c \uc785\ub825\ub9cc \ub2e4\uc2dc \ub123\uc744 \uc218 \uc788\uc2b5\ub2c8\ub2e4.');
  const [whole, fraction = ''] = input.dt.split('.');
  const scale = 10n ** BigInt(fraction.length);
  const scaled = BigInt(whole + fraction) << 32n;
  const dt = scaled / scale;
  requireHistory(scaled % scale === 0n && dt > 0n && dt <= 0x7fffffffffffffffn &&
    Number.isInteger(input.keys_pressed) && input.keys_pressed >= 0 && input.keys_pressed <= 0xffffffff &&
    typeof input.last_key_name === 'string' &&
    [input.pointer_x_i32,input.pointer_y_i32].every(n => Number.isInteger(n) && n === (n | 0)),
    '\uc785\ub825\uac12\uc744 \uadf8\ub300\ub85c \ud45c\ud604\ud560 \uc218 \uc5c6\uc2b5\ub2c8\ub2e4.');
  return [input.keys_pressed, input.last_key_name,
    input.pointer_x_i32, input.pointer_y_i32, Number(dt >> 32n), Number(dt & 0xffffffffn)];
}

export function createPastMadiHistory({VM, authored, engine, limitBytes}) {
  requireHistory(typeof authored === 'string' && authored && engine?.source_sha256 &&
    Number.isSafeInteger(limitBytes) && limitBytes > 0, '\uc6d0\ubb38\u00b7\uc2e4\ud589\uae30\u00b7\uc800\uc7a5 \ud55c\ub3c4\uac00 \ud544\uc694\ud569\ub2c8\ub2e4.');
  const identity = structuredClone(engine);
  const frames = [];
  const points = new Map();
  let usedBytes = 0, blockedFrom = null;

  function record(state) {
    const madi = frames.length;
    const frame = state.state?.snapshot_v2?.public_observation_frames?.[madi];
    requireHistory(state.committed_madi === madi && frame?.committed_madi === madi &&
      frame.state_hash === state.state_hash && frame.input_snapshot_sha256 &&
      Array.isArray(frame.public_observations), '\ud655\uc815\ud55c \ub9c8\ub514\uac00 \uc774\uc5b4\uc9c0\uc9c0 \uc54a\uc2b5\ub2c8\ub2e4.');
    frames.push(structuredClone({
      frame, view: state.bogae_projection ?? null,
      display: state.output_display?.texts ?? state.output_log_texts ?? [],
    }));
  }

  function observation(madi) {
    requireHistory(Number.isSafeInteger(madi) && frames[madi], '\ud574\ub2f9 \ub9c8\ub514\uc758 \uad00\ucc30\uc774 \uc5c6\uc2b5\ub2c8\ub2e4.');
    const {frame, view, display} = frames[madi];
    return structuredClone({madi, observations: frame.public_observations, view, display});
  }

  function checkpoint({madi, artifact, parent, revision}) {
    requireHistory(frames[madi] && !points.has(madi) && typeof artifact === 'string' &&
      typeof parent === 'string' && typeof revision === 'string', '\uc800\uc7a5\uc810\uc758 \ub9c8\ub514 \ub610\ub294 \ud310\uc774 \ub9de\uc9c0 \uc54a\uc2b5\ub2c8\ub2e4.');
    const size = byteCount(artifact);
    if (usedBytes + size > limitBytes) {
      blockedFrom ??= madi;
      return false;
    }
    const saved = JSON.parse(artifact);
    const manifest = JSON.parse(saved.reproduction_manifest_json_utf8);
    const state = JSON.parse(saved.runtime_attachment.runtime_state_json_utf8);
    const recorded = state.state?.snapshot_v2?.public_observation_frames;
    requireHistory(saved.project_snapshot?.authored_project_json_utf8 === authored &&
      same(manifest.engine, identity) && state.committed_madi === madi &&
      recorded?.length === madi + 1 && recorded.every((row,i) =>
        row.state_hash === frames[i].frame.state_hash &&
        row.input_snapshot_sha256 === frames[i].frame.input_snapshot_sha256 &&
        same(row.public_observations, frames[i].frame.public_observations)),
      '\uc6d0\ubb38\u00b7\uc785\ub825\u00b7\uc2e4\ud589 \ud310 \ub610\ub294 \uad00\ucc30\uc774 \ub2e4\ub985\ub2c8\ub2e4.');
    points.set(madi, {artifact,parent,revision});
    usedBytes += size;
    return true;
  }

  function verify(index,now) {
    const frame = now.state?.snapshot_v2?.public_observation_frames?.[index];
    const expected = frames[index];
    requireHistory(now.committed_madi === index && now.state_hash === expected.frame.state_hash &&
      frame?.input_snapshot_sha256 === expected.frame.input_snapshot_sha256 &&
      same(frame.public_observations,expected.frame.public_observations) &&
      same(now.bogae_projection ?? null,expected.view) &&
      same(now.output_display?.texts ?? now.output_log_texts ?? [],expected.display),
      (index+1)+'\ubc88\uc9f8 \ub9c8\ub514\uc758 \uc785\ub825\u00b7\uc138\uacc4\u00b7\uad00\ucc30\u00b7\uadf8\ub9bc\u00b7\ucd9c\ub825\uc774 \ub2e4\ub985\ub2c8\ub2e4.');
  }

  function restorePlan(madi) {
    observation(madi);
    let start = -1;
    for (const index of points.keys()) if (index <= madi && index > start) start = index;
    requireHistory(start >= 0 && (blockedFrom === null || madi < blockedFrom),
      '이 마디에 쓸 저장점이 없습니다.');
    const steps = [];
    for (let index = start+1; index <= madi; index++) {
      const input = frames[index].frame.input_snapshot;
      fixedInput(input);
      steps.push({index,input:{keys:input.keys_pressed,lastKey:input.last_key_name,
        px:input.pointer_x_i32,py:input.pointer_y_i32,dtText:input.dt}});
    }
    return {start,point:{...points.get(start)},steps};
  }

  function fork(madi, current) {
    observation(madi);
    requireHistory(current.authored === authored && same(current.engine,identity),
      '\ub2e4\ub978 \uc6d0\ubb38\uc774\ub098 \uc2e4\ud589 \ud310\uc744 \uc11e\uc744 \uc218 \uc5c6\uc2b5\ub2c8\ub2e4.');
    let start = -1;
    for (const index of points.keys()) if (index <= madi && index > start) start = index;
    const point = points.get(start);
    const vm = point ? VM.from_saved_project_artifact_json(point.artifact,point.parent,point.revision)
      : VM.from_authored_project_json(authored);
    try {
      if (!point) vm.set_rng_seed(BigInt(frames[0].frame.input_snapshot.rng_base_seed));
      if (point) verify(start, JSON.parse(vm.get_state_json()));
      for (let index = start+1; index <= madi; index++) {
        vm.step_one_with_input_fixed64_v1(...fixedInput(frames[index].frame.input_snapshot));
        verify(index, JSON.parse(vm.get_state_json()));
      }
      return {vm, start, replayed: madi-start};
    } catch (error) {
      vm.free();
      throw error;
    }
  }
  return {record, observation, checkpoint, fork, restorePlan, verify,
    status: () => ({usedBytes, blockedFrom, latestPoint: Math.max(-1,...points.keys())})};
}
