import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmdirSync, unlinkSync, writeFileSync, writeSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { isAbsolute, relative, resolve, sep } from 'node:path';
import { isDeepStrictEqual } from 'node:util';

const args = process.argv.slice(2);
const native = args[0] === '--native';
const [caseRoot, componentRoot, resultPath] = native ? args.slice(1) : args;
if (args.length !== 3 || !caseRoot || !componentRoot || (!native && !resultPath)) {
  throw new Error('사용법: node run_lang_conformance_wasm.mjs 사례폴더 성분폴더 결과.json | --native 사례폴더 공용CLI');
}
const engine = native ? 'native' : 'wasm';
const portableReceiptCases = new Set(['V1-32A/거부', 'V1-33A/거부', 'V1-33B/거부']);

function failConformance(code, message, error) {
  const detail = error instanceof Error ? error.message : String(error);
  writeSync(2, `${code}: ${message}: ${detail}\n`);
  process.exit(2);
}

const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
function parseJson(bytes) {
  return JSON.parse(decoder.decode(bytes));
}
function isWithinRoot(root, target) {
  const within = relative(root, target);
  return within && !isAbsolute(within) && within !== '..' && !within.startsWith('..' + sep);
}

function localFile(root, name) {
  const target = resolve(root, name);
  assert(isWithinRoot(resolve(root), target), name);
  const actualTarget = realpathSync(target);
  assert(isWithinRoot(realpathSync(root), actualTarget), name + ': 연결된 파일이 지정한 폴더 밖에 있습니다');
  return readFileSync(actualTarget);
}

async function loadWasm(root) {
  const component = parseJson(localFile(root, 'FINAL.json'));
  function verifiedComponent(name) {
    const member = component.files.find(item => item.path === name);
    assert(member, name);
    const bytes = localFile(root, name);
    assert.equal(bytes.length, member.bytes, name);
    assert.equal(sha256(bytes), member.sha256, name);
    return bytes;
  }
  const js = verifiedComponent('wasm/ddonirang_tool.js');
  const wasm = verifiedComponent('wasm/ddonirang_tool_bg.wasm');
  const runtime = await import('data:text/javascript;base64,' + js.toString('base64'));
  runtime.initSync({ module: wasm });
  return { runtime, identity: { source: component.SOURCE, product: component.PRODUCT,
    wasm_sha256: sha256(wasm), js_sha256: sha256(js) } };
}
const publicExecutable = native ? process.env.DDN_LANG_CONFORMANCE_PUBLIC_CLI || null : null;
const executable = native ? resolve(publicExecutable ?? componentRoot) : null;
const authoredExecutable = native ? publicExecutable ?? process.env.DDN_LANG_CONFORMANCE_AUTHORED_CLI : null;
if (authoredExecutable) assert(isAbsolute(authoredExecutable), '제품 CLI는 절대 경로로 지정하세요');
const { runtime, identity } = native
  ? { identity: { native_sha256: sha256(readFileSync(executable)),
      native_entry: publicExecutable ? 'public' : 'management' } }
  : await loadWasm(componentRoot).catch(error =>
      failConformance('E_CLI_TEST_RUNNER', '고정 WASM 실행물을 준비할 수 없습니다', error));

const manifests = [];
const cases = [];
const ids = new Set();
try {
  for (const name of readdirSync(caseRoot).filter(name => /^사례(?:_추가[0-9]+)?\.json$/u.test(name)).sort()) {
    const raw = localFile(caseRoot, name);
    const data = parseJson(raw);
    assert(Array.isArray(data.cases), name);
    manifests.push({ path: name, bytes: raw.length, sha256: sha256(raw) });
    for (const row of data.cases) {
      if (!row.targets.includes(engine)) continue;
      assert(row.expected && typeof row.expected === "object" && !Array.isArray(row.expected), row.id);
      assert(!ids.has(row.id), '중복 사례: ' + row.id);
      ids.add(row.id);
      const input = localFile(caseRoot, row.source);
      assert.equal(input.length, row.source_bytes, row.id);
      assert.equal(sha256(input), row.source_sha256, row.id);
      const auxiliary = (row.auxiliary_inputs ?? []).map(input => {
        const bytes = localFile(caseRoot, input.path);
        assert.equal(sha256(bytes), input.sha256, input.path);
        return { ...input, bytes };
      });
      cases.push({ manifest: name, row, input, auxiliary });
    }
  }
  assert(cases.length > 0, engine + ' 사례가 없습니다');
} catch (error) {
  failConformance('E_CLI_TEST_INPUT', '적합성 사례를 읽을 수 없습니다', error);
}

function diagnostic(error, authoredRun = false, standalone = null) {
  const message = typeof error === 'string' ? error : String(error.message ?? error);
  try {
    const parsed = JSON.parse(message);
    if (parsed && typeof parsed === 'object') {
      const reported = parsed.diagnostics?.[0] ?? parsed;
      const range = reported.span ?? reported.source_span ?? parsed.source_span;
      // The shared standalone runner returns typed parse, preparation and
      // runtime diagnostics with byte offsets and no "encoding" field.
      const standaloneRange = standalone && reported === parsed && range === parsed.source_span &&
        ['execution_parse', 'source_type_check', 'runtime_execution', 'model_time_grid',
          'source_ingress', 'model_frontdoor_candidate', 'model_request_candidate', 'model_capability_candidate'].includes(parsed.phase) &&
        typeof parsed.source_path === 'string' &&
        resolve(standalone.cwd ?? process.cwd(), parsed.source_path) === resolve(standalone.path) &&
        Number.isSafeInteger(range?.start) && Number.isSafeInteger(range?.end) &&
        range.start >= 0 && range.start <= range.end && range.end <= standalone.bytes.length &&
        (standalone.bytes[range.start] & 0xc0) !== 0x80 &&
        (standalone.bytes[range.end] & 0xc0) !== 0x80;
      const byteRange = standaloneRange || range?.encoding === 'utf-8-byte' ||
        ((parsed.schema === 'ddn.local_project.error.v1' || authoredRun && parsed.phase === 'project_link_parse') &&
          range === parsed.source_span);
      const span = byteRange && Number.isInteger(range?.start) && Number.isInteger(range?.end)
        ? [range.start, range.end] : null;
      const code = reported.code ?? parsed.code ?? null;
      return { code, span, path: reported.source_path ?? parsed.source_path ?? null,
        phase: parsed.phase ?? null, raw: parsed };
    }
  } catch {
    // Existing logical input paths can surface a plain code and Korean message.
  }
  const readError = 'E_CLI_SOURCE_UTF8';
  if (native && standalone && message.startsWith(`${readError} ${standalone.path} `)) {
    return { code: readError, span: null, path: standalone.path, phase: 'source_ingress', raw: message };
  }
  const code = /^([A-Z][A-Z0-9_]+):/u.exec(message)?.[1] ?? null;
  return { code: code, span: null, phase: null, raw: message };
}

const virtualProjectKind = 'virtual_project_with_authored_files';
const authoredProjectKind = 'authored_project_create_request';
const authoredArtifactKind = 'authored_project_artifact';
const virtualProjectReasons = new Map([
  ['E_SYMBOL_NOT_EXPORTED', 'unexported_module_definition'],
  ['E_PROJECT_ENTRY_CONFLICT', 'conflicting_start_module_entry'],
]);

function runNative(row, file, input, args, rejectionStatus, program = executable, authoredStage = null, display = null, cwd = undefined) {
  const cliArgs = display === null ? args : ['--display-language', display, ...args];
  const process = spawnSync(program, cliArgs,
    { cwd, windowsHide: true, timeout: 120_000, maxBuffer: 16 * 1024 * 1024 });
  assert(readFileSync(file).equals(input), '사례 바이트 변경: ' + row.id);
  if (process.error || (process.status !== 0 && process.status !== rejectionStatus)) {
    return { harness_error: String(process.error ?? process.signal ?? process.status) };
  }
  if (process.status === 0) {
    const summary = parseJson(process.stdout);
    return authoredStage === 'create' ? { summary, artifactBytes: process.stdout } : { summary };
  }
  assert.equal(process.stdout.length, 0, '거부 뒤 성공 출력 게시: ' + row.id);
  const standalone = args[0] === 'run-summary' || args[0] === 'run' ? { path: file, bytes: input, cwd } : null;
  const rejected = diagnostic(decoder.decode(process.stderr), authoredStage === 'run', standalone);
  if (cwd && portableReceiptCases.has(row.id) && rejected.code) {
    // Product02 compares the same receipt on different hosts. Prove the
    // original diagnostic path before translating only its location fields.
    const relativePath = relative(cwd, file).split(sep).join('/');
    assert.equal(resolve(cwd, rejected.path), file, row.id);
    assert.equal(resolve(cwd, rejected.raw.source_path), file, row.id);
    assert.equal(resolve(cwd, rejected.raw.cause.source_path), file, row.id);
    const cause = JSON.parse(rejected.raw.cause.message);
    assert.equal(resolve(cwd, cause.source_path), file, row.id);
    rejected.path = relativePath;
    rejected.raw.source_path = relativePath;
    rejected.raw.cause.source_path = relativePath;
    rejected.raw.cause.message = JSON.stringify({ ...cause, source_path: relativePath });
  }
  return rejected.code ? { error: rejected, native_stdout_bytes: process.stdout.length, output_values: [] } :
    { harness_error: 'Native 진단을 읽을 수 없습니다: ' + rejected.raw };
}

function runAuthoredProject(row, source, file, input, requestedTicks) {
  if (!native) {
    const artifact = runtime.authored_project_operation('create', source);
    const project = runtime.authored_project_operation('source_project', artifact);
    let output;
    try {
      if (requestedTicks === 1) {
        output = runtime.wasm_project_run_summary_json(project, '', true, false);
      } else {
        const prepared = JSON.parse(runtime.wasm_project_prepare_link_json(project, '', true, false));
        const { source_profile } = JSON.parse(artifact);
        output = runtime.wasm_run_summary_with_authored_bogae_json(
          prepared.linked_execution_source, prepared.target_path, requestedTicks, source_profile, artifact);
      }
    } catch (error) {
      if (error instanceof WebAssembly.RuntimeError) throw error;
      return { stage: 'run', error: diagnostic(error, true) };
    }
    return { stage: 'run', summary: JSON.parse(output) };
  }
  if (!authoredExecutable) {
    return { unsupported: 'DDN_LANG_CONFORMANCE_PUBLIC_CLI에 고정된 작품자료 실행기를 지정하세요' };
  }
  identity.authored_native_sha256 ??= sha256(readFileSync(authoredExecutable));
  const created = runNative(row, file, input, ['작품자료', '만들기', file], 2, authoredExecutable, 'create');
  if (!created.summary) return { stage: 'create', ...created };
  assert.equal(created.summary.schema, 'ddn.authored_project_artifact.v1', row.id);
  const directory = mkdtempSync(resolve(tmpdir(), 'ddn-authored-conformance-'));
  const artifact = resolve(directory, 'artifact.json');
  const { artifactBytes } = created;
  let written = false;
  try {
    writeFileSync(artifact, artifactBytes, { flag: 'wx' });
    written = true;
    return { stage: 'run', ...runNative(row, artifact, artifactBytes,
      ['작품자료', '실행', artifact, '--마디수', String(requestedTicks)], 2, authoredExecutable, 'run') };
  } finally {
    if (written) unlinkSync(artifact);
    rmdirSync(directory);
  }
}

function runNativeLogicalInput(row, file, input, recordRequest, replayBinding, authored) {
  if (!publicExecutable) {
    return { unsupported: 'DDN_LANG_CONFORMANCE_PUBLIC_CLI에 고정된 기록·재생 실행기를 지정하세요' };
  }
  identity.logical_input_native_sha256 ??= sha256(readFileSync(publicExecutable));
  const directory = mkdtempSync(resolve(tmpdir(), 'ddn-logical-conformance-'));
  const tape = resolve(directory, 'input.tape');
  const request = resolve(caseRoot, recordRequest.path);
  const binding = resolve(caseRoot, replayBinding.path);
  const flags = authored ? ['--authored'] : [];
  try {
    const recorded = runNative(row, file, input, ['logical-record', file, request, tape, ...flags], 1, publicExecutable);
    const publishedTape = existsSync(tape);
    if (!recorded.summary) return { ...recorded, stage: 'record', published_tape: publishedTape,
      output_values: recorded.error ? [] : undefined };
    const tapeBytes = readFileSync(tape);
    assert(tapeBytes.length > 0, row.id);
    const replayed = runNative(row, file, input, ['logical-replay', file, tape, binding, ...flags], 1, publicExecutable);
    assert(readFileSync(tape).equals(tapeBytes), '재생이 테이프를 변경했습니다: ' + row.id);
    const tapeEvidence = { published_tape: true, tape_sha256: sha256(tapeBytes), tape_bytes: tapeBytes.length };
    if (!replayed.summary) return { ...replayed, stage: 'replay', ...tapeEvidence,
      output_values: replayed.error ? [] : undefined };
    return { summary: recorded.summary, replay: replayed.summary, ...tapeEvidence };
  } finally {
    if (existsSync(tape)) unlinkSync(tape);
    rmdirSync(directory);
    assert(readFileSync(request).equals(recordRequest.bytes), '기록 요청 바이트 변경: ' + row.id);
    assert(readFileSync(binding).equals(replayBinding.bytes), '재생 연결 바이트 변경: ' + row.id);
  }
}

function runSealedReplay(row, source, file, input) {
  const declaration = row.input;
  const readSealed = (member, digest) => {
    assert(typeof member === 'string' && typeof digest === 'string', row.id);
    const bytes = localFile(caseRoot, member);
    assert.equal(sha256(bytes), digest, member);
    return bytes;
  };
  const tape = readSealed(declaration.tape, declaration.tape_sha256);
  const contract = readSealed(declaration.contract, declaration.contract_sha256);
  const binding = parseJson(contract);
  assert.equal(binding.source_profile, row.source_profile, row.id);
  assert.match(binding.source_revision, /^sha256:[0-9a-f]{64}$/u, row.id);
  const evidence = {
    stage: 'replay',
    sealed_replay: { tape: declaration.tape, tape_sha256: sha256(tape), tape_bytes: tape.length,
      contract: declaration.contract, contract_sha256: sha256(contract),
      bound_source_revision: binding.source_revision, submitted_source_revision: 'sha256:' + sha256(input) },
  };
  if (native) {
    if (!publicExecutable) return { unsupported: '봉인 기록 재생에는 공식 Native CLI가 필요합니다' };
    const result = runNative(row, file, input, ['logical-replay', file,
      resolve(caseRoot, declaration.tape), resolve(caseRoot, declaration.contract)], 1);
    assert(localFile(caseRoot, declaration.tape).equals(tape), row.id);
    assert(localFile(caseRoot, declaration.contract).equals(contract), row.id);
    return { ...result, ...evidence, program_output_values: result.error ? [] : undefined };
  }
  const tapeInput = Uint8Array.from(tape);
  try {
    return { summary: JSON.parse(runtime.logical_input_replay(source, tapeInput, decoder.decode(contract))), ...evidence };
  } catch (error) {
    if (typeof error !== 'string') throw error;
    const rejected = diagnostic(error);
    if (!rejected.code) return { harness_error: '봉인 기록 재생 진단을 읽을 수 없습니다: ' + error };
    return { error: rejected, ...evidence, program_output_values: [] };
  } finally {
    assert(Buffer.from(tapeInput).equals(tape), row.id);
  }
}

function runProofObservation(row, source, file, input) {
  const profile = row.source_profile ?? 'v1-core-v25';
  if (profile !== 'v1-core-v25') return { unsupported: '조건부 증명 관찰은 v1-core-v25를 사용합니다' };
  let report;
  if (native) {
    if (!publicExecutable) return { unsupported: '증명 관찰에는 공식 Native CLI가 필요합니다' };
    const process = spawnSync(publicExecutable,
      ['check', file, '--source-profile', profile, '--조건부대수'],
      { windowsHide: true, timeout: 120_000, maxBuffer: 16 * 1024 * 1024 });
    assert(readFileSync(file).equals(input), '사례 바이트 변경: ' + row.id);
    if (process.error || ![0, 2].includes(process.status) || !process.stdout.length) {
      return { harness_error: String(process.error ?? process.signal ?? process.stderr) };
    }
    report = parseJson(process.stdout);
    assert.equal(process.status, report.status === 'accepted' ? 0 : 2, row.id);
  } else {
    report = JSON.parse(runtime.wasm_observe_algebra_source_json(source, row.source));
  }
  assert.equal(report.observation_only, true, row.id);
  assert.equal(report.source_sha256, sha256(input), row.id);
  assert.equal(report.source_bytes, input.length, row.id);
  const sourcePath = native ? file : row.source;
  assert.equal(resolve(report.source_path), resolve(sourcePath), row.id);
  if (report.status === 'not_checked') return { unsupported: '확인된 증명 관찰 결과가 없습니다' };
  if (report.status === 'accepted') return { summary: report, proof_observation: true };
  assert.equal(report.status, 'rejected', row.id);
  const raw = report.diagnostic;
  assert(typeof raw?.code === 'string' && raw.code.length > 0, row.id);
  const { start, end } = raw.span ?? {};
  const span = Number.isSafeInteger(start) && Number.isSafeInteger(end) && start >= 0 &&
    start <= end && end <= input.length && (input[start] & 0xc0) !== 0x80 &&
    (input[end] & 0xc0) !== 0x80 ? [start, end] : null;
  return { report, proof_observation: true, error: { code: raw.code, span, path: report.source_path, raw } };
}


function runCardGoal(row, source, file, input) {
  const profile = row.source_profile ?? 'v1-core-v25';
  if (profile !== 'v1-core-v25') return { unsupported: '카드 목표 해소는 v1-core-v25를 사용합니다' };
  const sourcePath = native ? file : row.source;
  function failure(message) {
    // The existing notebook entrypoint emits the same location-prefixed
    // presentation on both platforms. Trust only this submitted file.
    const prefix = sourcePath + ':';
    const match = message.startsWith(prefix) &&
      /^(\d+)\.\.(\d+) ([A-Z][A-Z0-9_]+):/u.exec(message.slice(prefix.length));
    if (!match) return { harness_error: message };
    const [start, end] = match.slice(1, 3).map(Number);
    const span = Number.isSafeInteger(start) && Number.isSafeInteger(end) && start <= end &&
      end <= input.length && (input[start] & 0xc0) !== 0x80 && (input[end] & 0xc0) !== 0x80
      ? [start, end] : null;
    return { card_goal: true, error: { code: match[3], span, path: sourcePath, raw: message } };
  }

  let report;
  if (native) {
    if (!publicExecutable) return { unsupported: '카드 목표 해소에는 공식 Native CLI가 필요합니다' };
    const process = spawnSync(publicExecutable, ['math-notebook', file, '--source-profile', profile], {
      windowsHide: true, timeout: 120_000, maxBuffer: 16 * 1024 * 1024,
    });
    assert(readFileSync(file).equals(input), '사례 바이트 변경: ' + row.id);
    if (process.error || process.signal) return { harness_error: String(process.error ?? process.signal) };
    if (process.status === 1 && !process.stdout.length) {
      return { ...failure(decoder.decode(process.stderr)), native_exit: process.status };
    }
    if (process.status !== 0) return { harness_error: decoder.decode(process.stderr) };
    report = parseJson(process.stdout);
  } else {
    let raw;
    try {
      raw = runtime.wasm_math_notebook_observe(source, sourcePath);
    } catch (error) {
      if (typeof error !== 'string') throw error;
      return failure(error);
    }
    report = JSON.parse(raw);
  }
  assert.equal(resolve(report.source_path), resolve(sourcePath), row.id);
  assert.equal(report.source_sha256, sha256(input), row.id);
  assert.equal(report.unconditional_proof_issued, false, row.id);
  assert.equal(report.checked_refutation_issued, false, row.id);
  assert.equal(report.goal_status, 'resolved', row.id);
  return { card_goal: true, summary: report, ...(native ? { native_exit: 0 } : {}) };
}

function runSourceAnalysis(row, source, file, input) {
  const profile = row.invocation?.source_profile ?? row.source_profile ?? 'v1-core-v25';
  const sourcePath = native ? file : row.source;
  let report;
  let exit;
  if (native) {
    if (!publicExecutable) return { unsupported: '원문 분석에는 공식 Native CLI가 필요합니다' };
    const process = spawnSync(publicExecutable, ['check', file, '--source-profile', profile], {
      windowsHide: true, timeout: 120_000, maxBuffer: 16 * 1024 * 1024,
    });
    assert(readFileSync(file).equals(input), '사례 바이트 변경: ' + row.id);
    if (process.error || ![0, 1].includes(process.status) || !process.stdout.length) {
      return { harness_error: String(process.error ?? process.signal ?? process.stderr) };
    }
    report = parseJson(process.stdout);
    exit = process.status;
  } else {
    report = JSON.parse(runtime.wasm_source_analysis_snapshot_json(JSON.stringify({
      source_text: source, path: sourcePath, analysis_generation: 0, source_profile_identity: profile,
    })));
  }
  assert.equal(report.schema, 'ddn.source_analysis_snapshot.candidate.v1', row.id);
  assert.equal(report.source_profile_identity, profile, row.id);
  assert.equal(report.analysis_generation, 0, row.id);
  assert.match(report.source_revision_identity, /^blake3:[0-9a-f]{64}$/u, row.id);
  if (native) assert.equal(exit, report.outcome === 'ACCEPTED' ? 0 : 1, row.id);
  if (report.outcome === 'UNSUPPORTED') return { unsupported: '원문 분석이 요청된 글판을 지원하지 않습니다' };
  const result = { stage: 'source_analysis', analysis: report, output_values: [],
    ...(native ? { native_exit: exit } : {}) };
  if (report.outcome === 'ACCEPTED') return result;
  assert.equal(report.outcome, 'REJECTED', row.id);
  const first = report.diagnostics[0];
  assert(first?.code && resolve(first.path) === resolve(sourcePath), row.id);
  const error = diagnostic(JSON.stringify(report));
  if (error.span) {
    const [start, end] = error.span;
    assert(start >= 0 && start <= end && end <= input.length &&
      (input[start] & 0xc0) !== 0x80 && (input[end] & 0xc0) !== 0x80, row.id);
  }
  return { ...result, error };
}

function runWasmMadiBoundary(row, source, input, profile, ticks) {
  const vm = new runtime.DdnWasmVm('');
  try {
    vm.update_logic_with_source_profile(source, profile, row.source);
    const identity = JSON.parse(vm.get_debug_source_identity_json());
    assert.equal(identity.source_bytes_sha256, sha256(input), row.id);
    for (let i = 0; i < ticks; i++) {
      const beforeBytes = vm.get_state_json();
      try {
        vm.step_one();
      } catch (error) {
        if (typeof error !== 'string') throw error;
        const before = JSON.parse(beforeBytes);
        const afterBytes = vm.get_state_json();
        const after = JSON.parse(afterBytes);
        const priorCommitObserved = i > 0 && before.tick_id === i && before.committed_madi === i - 1;
        return {
          error: diagnostic(error, false, { path: row.source, bytes: input }),
          failed_tick_partial_output: !isDeepStrictEqual(
            before.resources?.value_json?.output_log ?? [], after.resources?.value_json?.output_log ?? []),
          prior_committed_tick_remains: i === ticks - 1 && priorCommitObserved && beforeBytes === afterBytes,
          madi_boundary: { identity, failed_tick_id: i, requested_ticks: ticks, before, after,
            before_sha256: sha256(beforeBytes), after_sha256: sha256(afterBytes) },
        };
      }
    }
    return { summary: JSON.parse(vm.get_state_json()) };
  } finally {
    vm.free();
  }
}
function run(row, source, auxiliary, input) {
  const file = resolve(caseRoot, row.source);
  const authoredLogicalInput = row.source_kind === authoredArtifactKind;
  const specifiedTicks = row.input?.requested_ticks;
  const requestedTicks = specifiedTicks === undefined ? 1 : specifiedTicks;
  // Native expects a positive count and the WASM binding takes an i32.
  const validRequestedTicks = Number.isSafeInteger(requestedTicks) && requestedTicks >= 1 && requestedTicks <= 0x7fffffff;
  if (row.entry === 'proof_observation') return runProofObservation(row, source, file, input);
  if (row.expected.phase === 'goal_resolution') return runCardGoal(row, source, file, input);
  if (row.expected.stage === 'source_analysis') return runSourceAnalysis(row, source, file, input);
  if (row.input && ['tape', 'tape_sha256', 'contract', 'contract_sha256'].some(key => key in row.input)) {
    return runSealedReplay(row, source, file, input);
  }
  if (row.source_kind === authoredProjectKind) {
    if (auxiliary.length !== 0) {
      return { unsupported: '작성 작품의 별도 입력 실행 연결이 공급되지 않았습니다' };
    }
    if (!validRequestedTicks) {
      return { harness_error: 'input.requested_ticks는 1부터 2147483647까지의 정수여야 합니다' };
    }
    return runAuthoredProject(row, source, file, input, requestedTicks);
  }
  if (row.source_kind === virtualProjectKind) {
    if (auxiliary.length !== 0 || (row.input?.requested_ticks ?? 1) !== 1) {
      return { unsupported: '가상 작품 실행은 별도 입력 없는 한 마디만 지원합니다' };
    }
    if (native) return runNative(row, file, input, ['project-run', '--virtual', file], 2);
    return { summary: JSON.parse(runtime.wasm_project_run_summary_json(source, '', false, false)) };
  }
  if (!authoredLogicalInput && row.source.endsWith('.project.json')) {
    return { unsupported: '이 작품 사례에 필요한 작성 자료 실행 입구가 연결되지 않았습니다' };
  }
  if (!authoredLogicalInput && auxiliary.length === 0) {
    if (!validRequestedTicks) {
      return { harness_error: 'input.requested_ticks는 1부터 2147483647까지의 정수여야 합니다' };
    }
    const profile = row.invocation?.source_profile ?? row.source_profile ?? 'v1-core-v25';
    if (typeof profile !== 'string' || profile.length === 0) {
      return { harness_error: 'invocation.source_profile은 비어 있지 않은 글이어야 합니다' };
    }
    if (native) {
      const command = publicExecutable ? 'run' : 'run-summary';
      // Product02 compares the logical receipt across checkout locations.
      const cwd = process.env.DDN_PRODUCT02_PORTABLE_RECEIPT === '1' && portableReceiptCases.has(row.id)
        ? resolve(caseRoot) : undefined;
      const args = [command, cwd ? relative(cwd, file) : file, '--source-profile', profile, '--madi', String(requestedTicks)];
      if (publicExecutable) args.push('--json');
      if (row.invocation?.native_display !== undefined) {
        const languages = row.invocation.native_display;
        if (!Array.isArray(languages) || languages.length === 0 ||
            languages.some(language => !['ko', 'ja'].includes(language)) ||
            new Set(languages).size !== languages.length) {
          return { harness_error: 'invocation.native_display는 중복 없는 ko·ja 목록이어야 합니다' };
        }
        if (!publicExecutable) {
          return { unsupported: '표시 말씨 검사는 공식 Native CLI가 필요합니다' };
        }
        const displayResults = {};
        for (const language of languages) {
          const result = runNative(row, file, input, args, 1, executable, null, language, cwd);
          if (result.harness_error) return result;
          displayResults[language] = result;
        }
        return { displayResults, profile };
      }
      return runNative(row, file, input, args, 1, executable, null, null, cwd);
    }
    if (row.expected.prior_committed_tick_remains != null || row.expected.failed_tick_partial_output != null) {
      return runWasmMadiBoundary(row, source, input, profile, requestedTicks);
    }
    try {
      const value = runtime.wasm_run_summary_with_source_profile_json(source, row.source, requestedTicks, profile);
      return { summary: JSON.parse(value) };
    } catch (error) {
      if (typeof error !== 'string' && error?.constructor !== Error) throw error;
      const rejected = diagnostic(error, false, { path: row.source, bytes: input });
      const typedRejection = typeof rejected.code === 'string' && rejected.code.startsWith('E_') &&
        rejected.raw?.code === rejected.code && rejected.raw?.source_path === row.source &&
        ['execution_parse', 'source_type_check', 'runtime_execution'].includes(rejected.phase);
      // A typed exception from the standalone entry returned no output summary.
      return typedRejection ? { error: rejected, output_values: [] } : { error: rejected };
    }
  }
  const logicalInput = row.input?.logical_input;
  const recordRequest = authoredLogicalInput
    ? auxiliary.find(input => input.path === logicalInput?.record_request)
    : auxiliary.find(input => /(?:정상입력|마디충돌입력)\.json$/u.test(input.path));
  const replayBinding = authoredLogicalInput
    ? auxiliary.find(input => input.path === logicalInput?.replay_binding)
    : auxiliary.find(input => input.path === 'T14_기대입력계약.json');
  if ((!authoredLogicalInput && !row.id.startsWith('T14/')) || auxiliary.length !== 2 ||
      !recordRequest || !replayBinding || recordRequest === replayBinding) {
    return { unsupported: '명시 입력이 있는 이 사례의 실행 연결이 공급되지 않았습니다' };
  }
  if (native) return runNativeLogicalInput(row, file, input, recordRequest, replayBinding, authoredLogicalInput);
  return runWasmLogicalInput(row, source, recordRequest, replayBinding, authoredLogicalInput);
}

function runWasmLogicalInput(row, source, recordRequest, replayBinding, authored) {
  const record = authored ? runtime.authored_logical_input_record_v3 : runtime.logical_input_record;
  const replay = authored ? runtime.authored_logical_input_replay_v3 : runtime.logical_input_replay;
  let rawRecord;
  try {
    rawRecord = record(source, decoder.decode(recordRequest.bytes));
  } catch (error) {
    if (typeof error !== 'string' && error?.constructor !== Error) throw error;
    return { stage: 'record', error: diagnostic(error), published_tape: false, output_values: [] };
  }
  const recorded = JSON.parse(rawRecord);
  const tape = recorded.tape_bytes;
  assert(Array.isArray(tape) && tape.length > 0 && tape.every(n => Number.isInteger(n) && 0 <= n && n <= 255));
  const tapeBytes = Uint8Array.from(tape);
  const tapeEvidence = { published_tape: true, tape_sha256: sha256(tapeBytes), tape_bytes: tapeBytes.length };
  let rawReplay;
  try {
    rawReplay = replay(source, tapeBytes, decoder.decode(replayBinding.bytes));
  } catch (error) {
    if (typeof error !== 'string') throw error;
    const rejected = diagnostic(error);
    if (!rejected.code) return { harness_error: 'WASM 재생 진단을 읽을 수 없습니다: ' + rejected.raw };
    return { error: rejected, stage: 'replay', ...tapeEvidence, output_values: [] };
  } finally {
    assert.equal(sha256(tapeBytes), tapeEvidence.tape_sha256, '재생이 테이프를 변경했습니다: ' + row.id);
  }
  return { summary: recorded.summary, replay: JSON.parse(rawReplay), ...tapeEvidence };
}

function readObservation(summary, expected) {
  const tables = summary.public_observation_table_projection?.tables;
  if (!Array.isArray(tables) || tables.length !== 1) return null;
  const table = tables[0];
  if (!Array.isArray(table.columns) || !Array.isArray(table.rows)) return null;
  const columns = table.columns.map(col => ({ name: col.identity?.name ?? col.label, unit: col.unit ?? '' }));
  const rows = table.rows.map(row => ({
    states: row.cells?.map(cell => cell.status),
    values: row.cells?.map(cell => cell.value_canon),
  }));
  if (Array.isArray(expected.columns)) return { columns, rows };
  if (rows.length !== 1) return null;
  const observed = {};
  for (const key of Object.keys(expected)) {
    const i = columns.findIndex(col => col.name === key);
    if (i < 0 || rows[0].states?.[i] !== 'present') return null;
    const { unit } = columns[i];
    const raw = rows[0].values?.[i];
    if (typeof raw !== 'string' || (unit && !raw.endsWith('@' + unit))) return null;
    observed[key] = { exact_number: unit ? raw.slice(0, -1 - unit.length) : raw, unit };
  }
  return observed;
}

function sourceParseMessage(error, sourcePath, code = 'E_PARSE', allowUnformatted = false) {
  if (error?.code !== code || !error.span) return undefined;
  const [start, end] = error.span;
  // Native surfaces a source-analysis projection, WASM the original parse cause.
  const cause = error.raw?.cause;
  if (error.phase === 'execution_parse' && cause?.phase === 'lang_parse' &&
    cause.code === code && cause.source_path === error.path &&
    cause.source_span?.start === start && cause.source_span?.end === end) return cause.message;
  const projected = error.raw?.schema === 'ddn.source_analysis_snapshot.candidate.v1' &&
    error.raw.outcome === 'REJECTED' && error.raw.diagnostics?.[0];
  if (projected?.code === code && projected.span?.encoding === 'utf-8-byte' &&
      projected.span.start === start && projected.span.end === end &&
      typeof projected.path === 'string' && resolve(projected.path) === resolve(native ? caseRoot : '.', sourcePath) &&
      typeof projected.message === 'string') {
    const formatted = /^파싱 실패: (.+) \(\d+:\d+\)$/u.exec(projected.message.split('\n', 1)[0]);
    return formatted?.[1] ?? (allowUnformatted ? projected.message : undefined);
  }
  return undefined;
}

function missingParticlePinReason(error, sourcePath, input) {
  const message = sourceParseMessage(error, sourcePath);
  if (!message) return undefined;
  const [start, end] = error.span;
  if (start < 0 || end > input.length || start >= end) return undefined;
  const particle = input.subarray(start, end).toString('utf8');
  const missing = message === `조사 '${particle}'에 해당하는 핀이 없습니다` ||
    /^`[^`]+`에는 조사 `([^`]+)`로 받는 자리가 없습니다\./u.exec(message)?.[1] === particle;
  if (!/^\p{Script=Hangul}+$/u.test(particle) || !missing) return undefined;
  return input[start - 1] === 0x29 ? 'outer_particle_has_no_owned_pin' : 'particle_has_no_owned_pin';
}

function unknownExplicitPin(error, sourcePath, input) {
  const message = sourceParseMessage(error, sourcePath);
  if (!message) return undefined;
  const [start, end] = error.span;
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) ||
      start < 0 || start >= end || end >= input.length ||
      (input[start] & 0xc0) === 0x80 || (input[end] & 0xc0) === 0x80) return undefined;
  const label = decoder.decode(input.subarray(start, end));
  const afterLabel = decoder.decode(input.subarray(end));
  if (message === `핀 '${label}'을 찾을 수 없습니다` && /^[ \t]*=(?!=)/u.test(afterLabel)) {
    return 'unknown_explicit_pin';
  }
  return undefined;
}

function duplicateNamedArgument(error, sourcePath, input) {
  const message = sourceParseMessage(error, sourcePath, 'E_PARSE_CALL_PIN_DUPLICATE');
  if (!message) return false;
  const [start, end] = error.span;
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) ||
      start < 0 || start >= end || end >= input.length ||
      (input[start] & 0xc0) === 0x80 || (input[end] & 0xc0) === 0x80) return false;
  const label = input.subarray(start, end).toString('utf8');
  const afterLabel = input.subarray(end).toString('utf8');
  return (message === `핀 '${label}'에 인자가 중복되었습니다` ||
    message === `핀 '${label}' 인자가 중복되었습니다`) && /^[ 	]*=(?!=)/u.test(afterLabel);
}

function genericConflictRanges(error, sourcePath, input) {
  const code = 'E_GENERIC_UNIFY_CONFLICT';
  if (error?.code !== code) return undefined;
  const raw = error.raw;
  let ranges;
  if (raw?.schema === 'ddn.source_analysis_snapshot.candidate.v1' && raw.outcome === 'REJECTED') {
    const expectedPath = resolve(caseRoot, sourcePath);
    const related = raw.diagnostics?.filter(item => item.code === code);
    if (related?.length !== 2 || !related.every(item => item.span?.encoding === 'utf-8-byte' &&
        typeof item.path === 'string' && resolve(item.path) === expectedPath)) return undefined;
    ranges = related.map(item => item.span);
  } else {
    const cause = raw?.cause;
    if (error.phase !== 'source_type_check' || cause?.phase !== error.phase ||
        cause.code !== code || cause.source_path !== error.path || error.path !== sourcePath) return undefined;
    ranges = [cause.source_span, raw.source_span];
  }
  if (!ranges.every(range => Number.isSafeInteger(range?.start) && Number.isSafeInteger(range?.end) &&
      range.start >= 0 && range.start < range.end && range.end <= input.length &&
      (input[range.start] & 0xc0) !== 0x80 && (input[range.end] & 0xc0) !== 0x80)) return undefined;
  return ranges.map(({ start, end }) => [start, end]);
}

function proofSourceTerms(expressions, parameters) {
  if (!Array.isArray(expressions) || !Array.isArray(parameters) ||
      expressions.some(expression => typeof expression !== 'string')) return undefined;
  const names = new Map(parameters.map(({ kernel_symbol, name }) => [kernel_symbol, name]));
  if (names.size !== parameters.length) return undefined;
  let unbound = false;
  const terms = expressions.map(expression => expression.replace(/\bp[0-9]+\b/gu, symbol => {
    const name = names.get(symbol);
    if (typeof name === 'string' && name.length) return name;
    unbound = true;
    return symbol;
  }));
  return unbound ? undefined : terms;
}

function uncommittedModelFailure(error) {
  const cause = error?.raw?.cause;
  if (cause?.code !== error?.code || cause?.phase !== error?.phase ||
      cause?.source_path !== error?.path || typeof cause?.message !== 'string') return undefined;
  let report;
  try { report = JSON.parse(cause.message); } catch { return undefined; }
  const receipt = report?.receipt;
  if (report?.schema !== 'ddn.model_execution_failure.candidate.v1' || report.status !== 'failed' ||
      report.candidate_code !== error.code || report.phase !== error.phase || report.source_path !== error.path ||
      receipt?.status !== 'failure' || receipt.atomic_commit_outcome !== 'not_committed' ||
      receipt.result_pack_hash !== null || typeof report.pre_state_hash !== 'string' ||
      report.pre_state_hash !== report.post_state_hash) return undefined;
  return report;
}

function modelRejection(error) {
  const receipt = uncommittedModelFailure(error)?.receipt;
  if (!receipt) return undefined;
  if (error.code === 'E_MODEL_TIME_GRID_MISMATCH' && error.phase === 'model_time_grid' &&
      error.raw.offending_field === '내줌간격') return 'observation_interval_not_integer_multiple_of_calculation_step';
  if (error.code === 'E_MODEL_RECIPE_BINDING_MISMATCH_CANDIDATE' && error.phase === 'model_request_candidate' &&
      error.raw.offending_field === '푸는법' && receipt.solve_method?.fallback === false) {
    return 'explicit_recipe_binding_failed_no_fallback';
  }
  if (error.code === 'E_MODEL_EVENT_RUNTIME_OPEN_CANDIDATE' && error.phase === 'model_capability_candidate') {
    return 'event_reset_not_supported_in_selected_current_model_profile';
  }
  return undefined;
}

function supersededSolverPin(actual, sourcePath, input) {
  const { error } = actual;
  const code = 'E_MODEL_RUN_PIN_UNKNOWN_CANDIDATE';
  if (error?.code !== code || !error.span || actual.summary !== undefined) return undefined;
  const [start, end] = error.span;
  if (!/^방법[ \t]*=[ \t]*정밀한방법$/u.test(input.subarray(start, end).toString('utf8'))) return undefined;
  if (native) {
    const snapshot = error.raw;
    const issued = snapshot?.diagnostics?.[0];
    if (!rejectedBeforeExecution(actual) || snapshot.diagnostics?.length !== 1 ||
        issued?.code !== code || issued.message !== '알 수 없는 풀기 고정 핀: 방법' ||
        typeof issued.path !== 'string' || resolve(issued.path) !== resolve(caseRoot, sourcePath)) return undefined;
  } else {
    const report = uncommittedModelFailure(error);
    if (!report || error.phase !== 'model_frontdoor_candidate' || error.path !== sourcePath ||
        error.raw.offending_field !== '방법' || report.receipt.solve_method?.fallback !== false ||
        !isDeepStrictEqual(report.provenance, error.span)) return undefined;
  }
  return [start, start + Buffer.byteLength('방법')];
}

function modelResultValues(model) {
  const pack = model?.result_pack;
  if (pack?.schema !== 'ddn.model_result_pack.candidate.v1' || !Array.isArray(pack.ordered_fields)) return undefined;
  const fields = pack.ordered_fields;
  if (!fields.every(field => typeof field?.name === 'string' && typeof field.value_canon === 'string') ||
      new Set(fields.map(field => field.name)).size !== fields.length) return undefined;
  return Object.fromEntries(fields.map(field => [field.name, field.value_canon]));
}

function modelObservationTimes(summary, time) {
  const projection = summary.public_observation_table_projection;
  const tables = projection?.tables;
  if (projection?.schema !== 'ddn.public_observation_table_projection.v2' ||
      !Array.isArray(tables) || tables.length !== 1 || typeof time?.time_unit !== 'string') return undefined;
  const { columns, rows } = tables[0];
  if (!Array.isArray(columns) || !Array.isArray(rows) || rows.length !== time.sample_count) return undefined;
  const axis = columns.flatMap((column, index) => column.unit === time.time_unit ? [index] : []);
  if (axis.length !== 1) return undefined;
  const cells = rows.map(row => row.cells?.[axis[0]]);
  if (!cells.every(cell => cell?.status === 'present' && typeof cell.value_canon === 'string')) return undefined;
  return cells.map(cell => cell.value_canon);
}

function rejectedBeforeExecution(actual) {
  const { error } = actual;
  if (!error || actual.summary !== undefined) return false;
  const rejectedAnalysis = error.raw?.schema === 'ddn.source_analysis_snapshot.candidate.v1' &&
    error.raw.outcome === 'REJECTED';
  if (actual.stage === 'source_analysis') return rejectedAnalysis;
  return native
    ? actual.native_stdout_bytes === 0 && rejectedAnalysis
    : error.phase === 'execution_parse' && error.raw?.cause?.phase === 'lang_parse';
}

function rejectsSourceBom(actual, sourcePath, input) {
  const { error } = actual;
  const code = 'E_SOURCE_UTF8_BOM_FORBIDDEN';
  if (error?.code !== code || !isDeepStrictEqual(error.span, [0, 3]) ||
      input[0] !== 0xef || input[1] !== 0xbb || input[2] !== 0xbf ||
      actual.summary !== undefined) return false;
  if (native) {
    const issued = error.raw?.diagnostics?.[0];
    return rejectedBeforeExecution(actual) && error.raw.diagnostics?.length === 1 &&
      issued?.code === code && typeof issued.path === 'string' &&
      resolve(issued.path) === resolve(caseRoot, sourcePath);
  }
  return error.phase === 'source_ingress' && error.path === sourcePath;
}

const sourceRejectionReasons = new Map([
  ['E_RESULT_FLOW_DESTINATION_PLACE_REQUIRED', 'non_writable_destination'],
  ['E_RESULTPLACE_CALL_FORM_FORBIDDEN', 'generated_form_as_result_place'],
  ['E_PARTICLE_NAME_AMBIGUOUS', 'ambiguous_name_particle'],
  ['E_RESULTPLACE_READ_FORBIDDEN', 'result_place_bare_read'],
  ['E_CHECK_NILADIC_CALL_REQUIRED', 'bare_name_not_a_niladic_call'],
  ['E_RESULTPLACE_TERMINAL_UNASSIGNED', 'terminal_requires_definite_result'],
  ['E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED', 'reachable_branch_without_result'],
  ['E_SUM_MATCH_BINDER_DUPLICATE', 'duplicate_payload_binder'],
  ['E_SUM_MATCH_EXHAUSTIVE_REQUIRED', 'missing_branch_without_default'],
  ['E_CONDITIONAL_REBINDING_UNASSIGNED', 'conditional_rebinding_requires_existing_definite_assignment'],
  ['E_BOIM_FIELD_NAME_REQUIRED', 'observation_field_name_required'],
  ['E_UNIT_MISMATCH', 'incompatible_dimensions'],
]);

function confirmedSourceRejection(actual, sourcePath, input) {
  const { error } = actual;
  const reason = sourceRejectionReasons.get(error?.code);
  if (!reason || !rejectedBeforeExecution(actual)) return undefined;
  if (error.path && resolve(error.path) !== resolve(native ? caseRoot : '.', sourcePath)) return undefined;
  const message = sourceParseMessage(error, sourcePath, error.code, true);
  if (typeof message !== 'string' || !message) return undefined;
  const [start, end] = error.span;
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start < 0 || start >= end ||
      end > input.length || (input[start] & 0xc0) === 0x80 || (input[end] & 0xc0) === 0x80) return undefined;
  if (error.code === 'E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED' &&
      message.includes('E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED: 반복이 0회면 ')) {
    return 'only_loop_body_assigns_result';
  }
  return reason;
}

function rangeCovers(outer, related) {
  return Array.isArray(related) && related.length === 2 && related.every(Number.isSafeInteger) &&
    outer[0] <= related[0] && related[0] < related[1] && related[1] <= outer[1];
}

function implicitRationalConversionRejection(error) {
  if (error?.code !== 'E_TYPE_MISMATCH' || !error.span) return undefined;
  const { raw } = error;
  const diagnostic = raw?.diagnostics?.length === 1 &&
    raw.schema === 'ddn.source_analysis_snapshot.candidate.v1' && raw.outcome === 'REJECTED'
    ? raw.diagnostics[0]
    : raw?.phase === 'source_type_check' ? raw : undefined;
  const prefix = 'E_TYPE_MISMATCH: 수 종류의 정적 공급을 확정할 수 없습니다: ';
  if (diagnostic?.code === error.code &&
      diagnostic.message?.startsWith(prefix + '나눔수를 바른수로 암묵 변환할 수 없습니다 (')) {
    return 'implicit_rational_to_integer';
  }
  return undefined;
}

function charimBoundsRejection(error) {
  const raw = error?.raw;
  if (error?.phase !== 'runtime_execution' || error.code !== 'E_RUNTIME_EXECUTION' ||
      !/^FATAL:CHARIM_INDEX_OUT_OF_RANGE(?: |$)/u.test(raw?.message ?? '') ||
      !/^0\.\.(?:0|[1-9][0-9]*)$/u.test(raw?.expected ?? '') ||
      !/^-?(?:0|[1-9][0-9]*)$/u.test(raw?.actual ?? '')) return undefined;
  const length = BigInt(raw.expected.slice(3));
  const position = BigInt(raw.actual);
  if (raw.offending_field === '차림.값' && position < 0n) return 'negative_runtime_index';
  if (raw.offending_field === '차림.바꾼값' && (position < 0n || position >= length)) {
    return 'out_of_bounds_replacement';
  }
  return undefined;
}

function namedStdlibTypeRejection(actual, sourcePath) {
  const { error } = actual;
  if (actual.summary !== undefined || (native && actual.native_stdout_bytes !== 0) ||
      error?.code !== 'E_VC17_ADMISSION' || error.phase !== 'runtime_execution' ||
      !error.span || error.span[0] >= error.span[1] || typeof error.path !== 'string' ||
      resolve(error.path) !== resolve(native ? caseRoot : '.', sourcePath)) return undefined;
  const { offending_field: pin, expected, actual: actualType, message } = error.raw;
  if (![pin, expected, actualType].every(value => typeof value === 'string' && value.length > 0) ||
      message !== 'E_VC17_ADMISSION: 표준 라이브러리 핀의 인자 타입이 일치하지 않습니다') return undefined;
  return expected === '차림' ? 'collection_pin_type_mismatch' : 'argument_type_not_admitted';
}

function findings(row, actual, input) {
  if (actual.displayResults) {
    return Object.entries(actual.displayResults).flatMap(([language, result]) =>
      findings(row, result, input).map(check => ({ ...check, field: `native.${language}.${check.field}` })));
  }
  const expected = row.expected;
  const checks = [];
  const compare = (field, want, have) => checks.push({
    field, status: have === undefined || have === null ? 'UNRESOLVED' :
      isDeepStrictEqual(want, have) ? 'MATCH' : 'DIFFERENT', expected: want, actual: have ?? null,
  });
  const unresolved = (field, want) => checks.push({
    field, status: 'UNRESOLVED', expected: want,
  });

  if (actual.card_goal) {
    compare('phase', expected.phase, 'goal_resolution');
    compare('status', expected.status, actual.error ? 'rejected' : actual.summary.goal_status);
    if (expected.same_head_parameter != null && actual.summary) {
      const { argument, left, right } = actual.summary;
      const hasArgument = Number.isSafeInteger(argument?.ast_id) && Number.isSafeInteger(argument?.start)
        && Number.isSafeInteger(argument?.end) && argument.start < argument.end && argument.end <= input.length;
      compare('same_head_parameter', expected.same_head_parameter, hasArgument &&
        isDeepStrictEqual(left?.argument_owner, argument) && isDeepStrictEqual(right?.argument_owner, argument));
    }
    if (expected.reason === 'goal_call_argument_not_bound_to_same_head') {
      compare('reason', expected.reason, actual.error?.code === 'E_PROOF_CARD_GOAL_ARGUMENT'
        ? expected.reason : actual.error?.code ?? actual.summary?.goal_status);
    }
    if (expected.diagnostic?.related_source_utf8 != null) {
      compare('diagnostic.related_source_utf8', expected.diagnostic.related_source_utf8,
        actual.error?.span ?? []);
    }
    return checks;
  }
  const model = actual.summary?.model_execution;
  const modelAccepted = model?.schema === 'ddn.model_execution.candidate.v1' &&
    model.status === 'completed' && model.atomic_commit === 'committed';
  const legacySolverPinSpan = supersededSolverPin(actual, row.source, input);
  const rejectedModelReason = legacySolverPinSpan ? 'superseded_solver_pin_no_compat_alias' : modelRejection(actual.error);
  const sourceBomRejected = rejectsSourceBom(actual, row.source, input);
  const sourceReason = confirmedSourceRejection(actual, row.source, input) ??
    unknownExplicitPin(actual.error, row.source, input);
  const stdlibTypeReason = namedStdlibTypeRejection(actual, row.source);
  const verifiedRejection = sourceBomRejected || rejectedModelReason || stdlibTypeReason;
  if (expected.termination != null || expected.status == null) {
    compare('termination', expected.termination, actual.error ? 'rejected' : 'success');
  }
  if (expected.status != null) {
    compare('status', expected.status, modelAccepted ? 'accepted' : rejectedModelReason ? 'rejected' : undefined);
  }
  if (row.source_kind === authoredProjectKind) {
    compare('authored_project.execution_stage', 'run', actual.stage);
    if (expected.related_source_path != null) compare('related_source_path', expected.related_source_path, actual.error?.path);
    if (expected.related_source_utf8 != null) compare('related_source_utf8', expected.related_source_utf8, actual.error?.span);
    if (expected.start_occurrences != null) compare('start_occurrences', expected.start_occurrences, actual.summary?.start_occurrences);
  }
  if (actual.error) {
    const { error } = actual;
    const expectedDiagnostic = expected.diagnostic;
    const expectedCode = (typeof expectedDiagnostic?.engine_code === 'string'
      ? expectedDiagnostic.engine_code : expectedDiagnostic?.engine_code?.[engine]) ??
      (typeof expectedDiagnostic?.code === 'string' ? expectedDiagnostic.code : undefined);
    const related = expectedDiagnostic?.related_source_utf8;
    const expectsGenericPair = expectedCode === 'E_GENERIC_UNIFY_CONFLICT' &&
      Array.isArray(related) && related.length === 2 && related.every(Array.isArray);
    const inputLocation = actual.stage === 'record' && error.raw?.phase === 'record_input'
      ? error.raw.input_location : undefined;
    if (expectedCode) compare('diagnostic.' + engine + '_code', expectedCode, error.code);
    else if (expectedDiagnostic && !inputLocation && !verifiedRejection && !sourceReason) {
      unresolved('diagnostic.' + engine + '_code', null);
    }
    if (expectedDiagnostic?.utf8_span) compare('diagnostic.utf8_span', expectedDiagnostic.utf8_span, error.span);
    else if (expectsGenericPair) {
      compare('diagnostic.related_source_utf8', related, genericConflictRanges(error, row.source, input));
    } else if (verifiedRejection && related != null) {
      compare('diagnostic.related_source_utf8', related, legacySolverPinSpan ?? error.span);
    } else if (sourceReason && related != null) {
      compare('diagnostic.related_source_utf8_covered', true, rangeCovers(error.span, related));
    } else if (expectedDiagnostic && !expectedDiagnostic.input_location &&
        (actual.stage !== 'replay' || expectedDiagnostic.utf8_span === null)) unresolved('diagnostic.utf8_span', null);
    if (expectedDiagnostic?.input_location) compare('diagnostic.input_location', expectedDiagnostic.input_location, inputLocation);
    if (Array.isArray(expected.output_values)) {
      const output = verifiedRejection ? [] : actual.output_values ??
        (rejectedBeforeExecution(actual) ? [] : undefined);
      compare('output_values_on_rejection', expected.output_values, output);
    }
    if (expected.program_output_values != null && actual.sealed_replay) {
      compare('program_output_values', expected.program_output_values, actual.program_output_values);
    }
    // Native rejects with empty stdout (checked by runNative), while the
    // standalone WASM API rejects by throwing before returning a run summary.
    if (expected.failed_tick_partial_output != null) {
      const published = actual.failed_tick_partial_output ??
        (Number.isSafeInteger(actual.native_stdout_bytes) ? actual.native_stdout_bytes !== 0 : undefined);
      compare('failed_tick_partial_output', expected.failed_tick_partial_output, published);
    }
    if (expected.prior_committed_tick_remains != null) {
      compare('prior_committed_tick_remains', expected.prior_committed_tick_remains, actual.prior_committed_tick_remains);
    }
    if (expected.program_output != null && row.invocation?.source_profile != null &&
        (native || error.phase === 'execution_parse')) {
      compare('program_output', expected.program_output, []);
    }
  } else {
    const summary = actual.summary ?? {};
    if (expected.result_values != null) {
      compare('result_values', expected.result_values, modelAccepted ? modelResultValues(model) : undefined);
    }
    const time = modelAccepted ? model.time_execution : undefined;
    if (expected.calculation_steps != null) {
      const steps = typeof time?.steps === 'string' && /^\d+$/u.test(time.steps) ? Number(time.steps) : undefined;
      compare('calculation_steps', expected.calculation_steps, Number.isSafeInteger(steps) ? steps : undefined);
    }
    if (expected.observation_times != null) {
      compare('observation_times', expected.observation_times, modelObservationTimes(summary, time));
    }
    for (const field of ['interpolation', 'endpoint_shortened']) {
      if (expected[field] != null) compare(field, expected[field], time?.[field]);
    }
    if (expected.meaning === 'runtime_enumeration') {
      const values = Object.values(summary.resources?.value_det ?? {});
      compare('meaning', expected.meaning,
        values.some(value => value?.type === 'set' && Array.isArray(value.items)) ? 'runtime_enumeration' : 'no_runtime_set');
    }
    if (expected.world_value != null) {
      const state = summary.channels?.filter(channel => channel.role === 'state');
      const value = state?.length === 1 ? summary.resources?.value_json?.[state[0].key] : undefined;
      compare('world_value', expected.world_value, value);
    }
    if (Array.isArray(expected.output_values)) {
      compare('output_values', expected.output_values, summary.output_log_texts ?? summary.runtime_output_log_texts ?? summary.output_display?.texts);
    }
    if (expected.structured_output) {
      compare('structured_output', expected.structured_output, readObservation(summary, expected.structured_output));
    }
    if (expected.records != null) compare('records', expected.records, summary.input_receipts?.length);
    if (expected.state_hash?.relation === 'record_equals_replay') {
      const pair = [summary.state_hash, actual.replay?.state_hash];
      compare('state_hash.record_equals_replay', true, pair.every(hash => typeof hash === 'string') ? pair[0] === pair[1] : null);
      if (Array.isArray(expected.output_values)) {
        compare('replay.output_values', expected.output_values, actual.replay?.output_display?.texts);
      }
    } else if (expected.state_hash != null) compare('state_hash', expected.state_hash, summary.state_hash);
    if (expected.declaration === 'explicit_empty_zero_rows') {
      // Successful preparation has verified the partition. The canonical
      // declaration must still show an explicit empty domain and no row.
      const canonical = summary.canonical_ddn;
      const empty = typeof canonical === 'string' &&
        /^[\p{L}_][^{}\r\n]*\([^{}\r\n]+\) := 조건별 \{\r?\n[ \t]+정의역: 비어있음\.\r?\n\}\./u.test(canonical);
      compare('declaration', expected.declaration, empty ? 'explicit_empty_zero_rows' : undefined);
    }
    if (actual.proof_observation) {
      const definitions = summary.definitions;
      if (expected.proof_status != null) {
        const conditional = definitions?.length > 0 && definitions.every(definition =>
          definition.status === 'accepted' && definition.conditional_definedness === true);
        compare('proof_status', expected.proof_status, conditional ? 'conditional' : undefined);
      }
      if (expected.retained_nonzero_conditions != null) {
        const terms = definitions?.map(definition =>
          proofSourceTerms(definition.retained_conditions, definition.parameters));
        compare('retained_nonzero_conditions', expected.retained_nonzero_conditions,
          terms?.length && terms.every(Array.isArray) ? terms.flat() : undefined);
      }
      if (expected.unconditional_proof_issued != null) {
        compare('unconditional_proof_issued', expected.unconditional_proof_issued, summary.unconditional_proof_issued);
      }
    }
  }
  const resources = actual.error ? undefined : actual.summary?.resources?.value_json;
  for (const [name, value] of Object.entries(expected.resource_values ?? {})) {
    const present = resources != null && Object.hasOwn(resources, name);
    compare('resource_values.' + name, { value }, present ? { value: resources[name] } : undefined);
  }
  if (expected.reason != null) {
    const error = actual.error;
    let reason = sourceBomRejected ? 'forbidden_source_bom' : rejectedModelReason ?? sourceReason ?? stdlibTypeReason;
    reason ??= charimBoundsRejection(error) ?? implicitRationalConversionRejection(error);

    const locatedReason = error?.code === 'E_SELECTION_KEY_MISSING'
      ? 'strict_map_key_not_found' : sourceRejectionReasons.get(error?.code);
    if (!reason && locatedReason === expected.reason && error?.span &&
        rangeCovers(error.span, expected.diagnostic?.related_source_utf8)) {
      reason = locatedReason;
    }
    if (expected.reason === 'duplicate_named_argument' && rejectedBeforeExecution(actual) &&
        duplicateNamedArgument(error, row.source, input)) {
      reason = 'duplicate_named_argument';
    }
    if (expected.reason === 'particle_has_no_owned_pin' || expected.reason === 'outer_particle_has_no_owned_pin') {
      reason = missingParticlePinReason(error, row.source, input);
      if (expected.related_source_utf8 != null) {
        compare('related_source_utf8', expected.related_source_utf8, error?.span);
      }
    }
    if (['zero_divisor', 'division_by_zero'].includes(expected.reason) && error?.code === 'E_RUNTIME_EXECUTION' &&
        error.phase === 'runtime_execution' && error.raw?.message === '0으로 나눌 수 없습니다') {
      reason = expected.reason;
    }
    if (actual.sealed_replay && error?.code === 'E_LOGICAL_INPUT_BINDING_MISMATCH' &&
        actual.sealed_replay.bound_source_revision !== actual.sealed_replay.submitted_source_revision) {
      reason = 'sealed_record_source_binding_mismatch';
    }
    if (actual.proof_observation && error?.code === 'E_PROOF_DEFINEDNESS_REQUIRED') {
      const obligation = /^E_PROOF_DEFINEDNESS_REQUIRED: E_SYMBOLIC_DEFINEDNESS_OBLIGATION_REQUIRED_INTERNAL nonzero\((.+)\)$/u
        .exec(error.raw.message)?.[1];
      if (obligation) {
        reason = 'missing_nonzero_evidence';
        if (expected.missing_expression != null) {
          const owners = actual.report.definitions?.filter(definition =>
            isDeepStrictEqual(definition.diagnostic, error.raw));
          const terms = owners?.length === 1 ? proofSourceTerms([obligation], owners[0].parameters) : undefined;
          compare('missing_expression', expected.missing_expression, terms?.[0]);
        }
      }
    }
    if (expected.reason === 'contradictory_condition_not_explicit_empty') {
      if (sourceParseMessage(error, row.source) === '조건별 구간 검사: 모순 조건을 명시 빈 함수로 대신하지 않습니다') {
        reason = 'contradictory_condition_not_explicit_empty';
      }
      if (expected.related_source_utf8 != null) {
        compare('related_source_utf8', expected.related_source_utf8, error?.span);
      }
    }
    if (expected.reason === 'ragged_explicit_tensor_conversion' &&
        error?.code === 'E_TENSOR_ADMISSION' && error.phase === 'runtime_execution' &&
        error.raw.actual === 'ShapeMismatch' && error.span) {
      reason = expected.reason;
    }
    if (expected.reason === 'text_join_separator_type_mismatch' &&
        error?.code === 'E_RUNTIME_TYPE_MISMATCH' && error.raw.offending_field === '사이글' &&
        error.raw.expected === '글' && error.raw.actual !== '글' &&
        isDeepStrictEqual(error.span, expected.diagnostic?.related_source_utf8)) {
      reason = expected.reason;
    }
    if (expected.reason === 'historical_enumeration_surface_in_current_execution' &&
        error?.code === 'E_SET_LITERAL_SURFACE' && error.span &&
        input.subarray(...error.span).equals(Buffer.from('모음', 'utf8'))) {
      reason = expected.reason;
    }
    if (expected.reason === 'migration_only_spelling_in_current_profile' &&
        error?.code === 'E_LOOKUP_MIGRATION_REQUIRED' && error.span &&
        input.subarray(...error.span).equals(Buffer.from('찾기?', 'utf8'))) {
      reason = expected.reason;
    }
    if (expected.reason === 'source_header_not_admitted_by_selected_profile') {
      const contextRequired = 'E_MULTILANG_CONTEXT_REQUIRED';
      if (error?.raw?.schema === 'ddn.source_analysis_snapshot.candidate.v1' &&
          error.raw.outcome === 'UNSUPPORTED' && error.code === contextRequired &&
          error.raw.source_profile_identity === row.invocation?.source_profile) {
        reason = expected.reason;
      } else if (error?.phase === 'execution_parse' && error.code === 'E_PARSE' &&
          error.raw?.message?.startsWith(contextRequired + ': ')) {
        reason = expected.reason;
      }
    }
    if (row.source_kind === authoredProjectKind && actual.stage === 'run' &&
        error?.phase === 'project_link_parse' && error.code === 'E_PROJECT_HOOK_OUTSIDE_SELECTED_START') {
      reason = 'hook_outside_selected_start_definition';
    }
    if (actual.stage === 'record' && error?.code === 'E_LOGICAL_INPUT_ORDER'
        && error.raw?.phase === 'record_input') {
      reason = error.raw.reason;
    }
    if (row.source_kind === virtualProjectKind && error?.raw?.schema === 'ddn.local_project.error.v1') {
      reason = virtualProjectReasons.get(error.code);
      if (error.code === 'E_PROJECT_START_DEFINITION' && error.raw.offending_field === 'start_definition') {
        if (error.raw.actual === 'missing_definition') reason = 'unresolved_start_definition';
        if (error.raw.actual === 'invalid_signature') reason = 'invalid_executable_start_definition';
      }
    }
    if (reason) compare('reason', expected.reason, reason);
    else unresolved('reason', expected.reason);
  }
  if (expected.published_tape != null && typeof actual.published_tape === 'boolean') {
    compare('published_tape', expected.published_tape, actual.published_tape);
  } else if (expected.published_tape != null) unresolved('published_tape', expected.published_tape);
  if (['record', 'replay', 'source_analysis'].includes(expected.stage)) compare('stage', expected.stage, actual.stage);
  else if (expected.stage != null) unresolved('stage', expected.stage);
  if (expected.publication != null) {
    const error = actual.error;
    const typedSumRejection = ['E_SUM_MATCH_BINDER_DUPLICATE', 'E_SUM_MATCH_EXHAUSTIVE_REQUIRED'].includes(error?.code);
    const publication = typedSumRejection && actual.stage !== 'source_analysis' && rejectedBeforeExecution(actual)
      ? { stdout: 'none', committed_state: 'none', state_hash: 'none', trace: 'none' } : undefined;
    compare('publication', expected.publication, publication);
  }
  for (const field of ['result_type_contract', 'return_contract']) {
    if (expected[field] != null) unresolved(field, expected[field]);
  }
  return checks;
}

const results = cases.map(({ row, manifest, input, auxiliary }) => {
  const base = {
    id: row.id, rows: row.rows, rd: row.rd, manifest, source: row.source,
    source_bytes: input.length, source_sha256: sha256(input),
    auxiliary_inputs: auxiliary.map(({ path, sha256 }) => ({ path, sha256 })),
    expected: row.expected,
  };
  let source;
  if (!native) {
    try { source = decoder.decode(input); }
    catch { return { ...base, status: 'NOT_RUN', reason: 'WASM 문자열 입구에 손실 없이 제공할 수 없는 UTF-8 바이트' }; }
    assert(Buffer.from(source, 'utf8').equals(input), row.id);
  }
  let actual;
  try {
    actual = run(row, source, auxiliary, input);
  } catch (error) {
    if (native || typeof error !== 'string' && !(error instanceof Error && error.constructor === Error)) {
      return { ...base, status: 'HARNESS_ERROR', message: String(error) };
    }
    actual = { error: diagnostic(error) };
  }
  if (actual.harness_error) return { ...base, status: 'HARNESS_ERROR', message: actual.harness_error };
  if (actual.unsupported) return { ...base, status: 'NOT_RUN', reason: actual.unsupported };
  const checks = findings(row, actual, input);
  const status = checks.some(check => check.status === 'DIFFERENT') ? 'DIFFERENT' :
    checks.some(check => check.status === 'UNRESOLVED') ? 'OBSERVED_WITH_UNRESOLVED_EXPECTATION' : 'MATCH';
  return { ...base, status, checks, actual };
});

const counts = {};
for (const row of results) counts[row.status] = (counts[row.status] ?? 0) + 1;
const report = {
  engine, ...identity, manifests,
  ['authored_rows_with_' + engine + '_cases']: [...new Set(results.flatMap(result => result.rows))].sort(),
  counts, cases: results,
};
if (native) console.log(JSON.stringify(report));
else {
  writeFileSync(resultPath, JSON.stringify(report, null, 2) + '\n', { flag: 'wx' });
  console.log(JSON.stringify(counts));
}
if (counts.HARNESS_ERROR) process.exitCode = 2;
else if (counts.DIFFERENT || (native && counts.MATCH !== cases.length)) process.exitCode = 1;
