import {createPastMadiHistory} from './past_madi.mjs';

// Keep temporary checkpoints off the run archive and out of user storage.
const histories = new WeakMap();
const limitBytes = 64 * 1024 * 1024;

export async function rememberPast(run, frame, owner, revision, interval) {
  if (!Number.isSafeInteger(interval) || interval < 1) return;
  if (!run.project_runtime_artifact_text || run.read_only_branch || owner.hasNativeSource()
      || run.execution_mode_decision?.mode !== 'live' || run.configured_madi !== 0) return;
  let data = histories.get(run);
  if (data?.failed) return;
  try {
    const madi = frame.wasm_state.committed_madi;
    const authored = run.project_runtime_artifact_text;
    if (frame.state_hash !== frame.wasm_state.state_hash || frame.frame_id !== madi)
      throw new Error('E_PAST_MADI_FRAME');
    if (data && (data.owner !== owner || data.authored !== authored))
      throw new Error('E_PAST_MADI_OWNER');
    const write = !data || ((madi+1)%interval === 0 && data.history.status().blockedFrom === null);
    const id = write ? revision() : null;
    const artifact = write ? await owner.exportSavedProjectArtifact('', id) : null;
    if (!data) {
      const engine = JSON.parse(JSON.parse(artifact).reproduction_manifest_json_utf8).engine;
      data = {owner, authored, history:createPastMadiHistory({authored,engine,limitBytes})};
      histories.set(run,data);
    }
    data.history.record(frame.wasm_state);
    if (write) data.history.checkpoint({madi,artifact,parent:'',revision:id});
  } catch(error) {
    histories.set(run,{failed:true});
    throw error;
  }
}

// The committed table already contains the historical rows. Keep its Rust
// provenance and present the selected frame without a VM call or a new step.
export function pastFrame(run, frame) {
  const data = histories.get(run);
  if (!data?.history || frame === run.frames.at(-1)) return frame;
  const seen = data.history.observation(frame.frame_id);
  return {...frame, past_observation_madi:seen.madi, wasm_state:{...frame.wasm_state, public_observations:seen.observations}};
}

export async function restorePast(run, frame, owner, bridge, profile, current) {
  const data = histories.get(run);
  if (!data?.history || data.owner !== owner || data.authored !== run.project_runtime_artifact_text
      || run.frames[frame.frame_id]?.state_hash !== frame.state_hash || !current())
    throw new Error('E_PAST_MADI_OWNER');
  const plan = data.history.restorePlan(frame.frame_id);
  const point = plan.point;
  const candidate = await bridge.createSession({
    ddnSourceText:run.execution_source, sourceProfileIdentity:profile,
    savedProjectArtifactText:point.artifact, expectedParentRevisionHex:point.parent,
    historyRevisionHex:point.revision,
  });
  try {
    const check = (index,state) => {
      if (!current() || run.frames[index]?.state_hash !== state.state_hash)
        throw new Error('E_PAST_MADI_CHANGED');
      data.history.verify(index,state);
    };
    check(plan.start,await candidate.getStateJson());
    for (const {index,input} of plan.steps) {
      check(index,await candidate.step({n:1,sourceText:run.execution_source,input}));
    }
    return candidate;
  } catch(error) {
    await candidate.close();
    throw error;
  }
}
