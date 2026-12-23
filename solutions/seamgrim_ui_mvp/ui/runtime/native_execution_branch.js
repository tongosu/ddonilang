import { nativeSourceRequest } from './native_source_transport.js';
import { requireSafeWorkbenchResult } from './execution_safety.js';

const fail = message => new Error(message);
const integer = value => Number.isSafeInteger(value) && value >= 0;

// This transports an already retained Native owner. No VM reset, source
// wrapping, world reconstruction, or new storage grant is available here.
export async function createNativeExecutionBranch({
  authoredProjectJson, parentRunId, madi, stateHash,
  executionModeDecision, executionSource, request = nativeSourceRequest, onAcquisition = null,
}) {
  if (typeof authoredProjectJson !== 'string' || !authoredProjectJson.trim()
      || typeof parentRunId !== 'string' || !parentRunId
      || !integer(madi) || typeof stateHash !== 'string' || !stateHash
      || executionModeDecision?.mode !== 'live'
      || typeof executionSource !== 'string' || !executionSource.trim()) {
    throw fail('E_EXECUTION_BRANCH_OWNER: 현재 원문에 결속된 Native 부모 실행이 필요합니다.');
  }
  const capturedSource = executionSource;
  const acquisitionKey = onAcquisition ? crypto.randomUUID() : null;
  if (onAcquisition) await onAcquisition({authored: authoredProjectJson, acquisitionKey});
  const opened = await request('readonly_branch_open', authoredProjectJson, {
    madi, parent_run_id: parentRunId, parent_state_hash: stateHash,
    ...(acquisitionKey ? {acquisition_key: acquisitionKey} : {}),
  });
  if (!opened || typeof opened.run_id !== 'string' || !opened.run_id
      || !integer(opened.branch_session) || opened.branch_session === 0
      || !integer(opened.next_tick) || opened.parent_run_id !== parentRunId
      || opened.branch_madi !== madi || opened.branch_state_hash !== stateHash
      || !['source_identity', 'revision_identity', 'lock_identity'].every(key => typeof opened[key] === 'string')
      || typeof opened.alpha_host_dt !== 'string' || !opened.alpha_host_dt) {
    throw fail('E_EXECUTION_BRANCH_RESPONSE: Native 갈래의 결속 정보를 확인하지 못했습니다.');
  }
  const binding = { run_id: opened.run_id, branch_session: opened.branch_session };
  let closed = false;
  let busy = false;
  let current = null;
  let nextTick = opened.next_tick;
  const readonly = () => { throw fail('E_EXECUTION_BRANCH_READ_ONLY: 이 갈래는 읽기 전용 실행입니다. 원래 저장본은 그대로입니다.'); };
  const requireOpen = () => {
    if (closed) throw fail('E_EXECUTION_BRANCH_CLOSED: 닫힌 갈래의 결과를 사용하지 않습니다.');
  };
  function deliveredInput(input) {
    if (input == null) return null;
    if (!input || typeof input !== 'object' || Array.isArray(input)
        || !integer(input.keys) || typeof input.lastKey !== 'string'
        || !Number.isInteger(input.px) || input.px < -2147483648 || input.px > 2147483647
        || !Number.isInteger(input.py) || input.py < -2147483648 || input.py > 2147483647
        || (input.dtText != null && input.dtText !== opened.alpha_host_dt)
        || (input.dt != null && input.dt !== Number(opened.alpha_host_dt))) {
      throw fail('E_EXECUTION_BRANCH_INPUT: 정확한 사람 입력과 기존 호스트 시간간격이 필요합니다.');
    }
    return { keys: input.keys, last_key: input.lastKey, pointer_x: input.px, pointer_y: input.py, dt: opened.alpha_host_dt };
  }
  return {
    getExecutionModeDecision: () => structuredClone(executionModeDecision),
    getConfiguredMadi: () => 0,
    hasNativeSource: () => true,
    nativeSourceSelection: () => null,
    isReadOnlyBranch: () => true,
    acquisitionKey: () => acquisitionKey,
    branchBinding: () => structuredClone(opened),
    updateLogic: readonly,
    configureProjectAssetsBinary: readonly,
    reset: readonly,
    setParam: readonly,
    exportSavedProjectArtifact: readonly,
    saveNativeCheckpoint: readonly,
    getStateJson: async () => {
      requireOpen();
      if (!current) throw fail('E_EXECUTION_BRANCH_NOT_STARTED: 명시적으로 갈래를 진행한 결과가 없습니다.');
      return structuredClone(current);
    },
    async step({ n = 1, input = null, sourceText = capturedSource } = {}) {
      requireOpen();
      if (busy) throw fail('E_EXECUTION_BRANCH_BUSY: 이전 마디의 응답을 기다려 주세요.');
      if (n !== 1 || sourceText !== capturedSource) {
        throw fail('E_EXECUTION_BRANCH_SOURCE: 같은 실행 원문에서 한 마디씩 진행해 주세요.');
      }
      const delivered = deliveredInput(input);
      busy = true;
      try {
        const reply = await request('readonly_branch_advance', authoredProjectJson, { ...binding, input: delivered });
        requireOpen();
        const engine = reply?.engine_state;
        const provenance = engine?.branch_provenance;
        const receipt = engine?.input_receipt;
        if (reply?.run_id !== binding.run_id || !engine || engine.schema !== 'seamgrim.engine_response.v0'
            || engine.state_hash !== reply.state_hash || provenance?.read_only !== true
            || provenance.run_id !== binding.run_id || provenance.parent_run_id !== parentRunId
            || provenance.branch_madi !== madi || provenance.branch_state_hash !== stateHash
            || !['source_identity', 'revision_identity', 'lock_identity'].every(key => provenance[key] === opened[key])
            || receipt?.input_snapshot?.madi !== nextTick || engine.committed_madi !== nextTick
            || !integer(engine.next_tick_id)
            || !/^[a-f0-9]{64}$/u.test(receipt?.input_snapshot_sha256 ?? '')) {
          throw fail('E_EXECUTION_BRANCH_RESPONSE: 현재 갈래·마디·입력에 결속되지 않은 결과입니다.');
        }
        requireSafeWorkbenchResult(engine);
        current = structuredClone(engine);
        nextTick = engine.next_tick_id;
        return structuredClone(current);
      } finally { busy = false; }
    },
    async close() {
      if (closed) return;
      closed = true;
      await request('readonly_branch_close', authoredProjectJson, binding);
    },
  };
}
