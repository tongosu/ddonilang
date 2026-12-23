import {produceTaxReport, observationTable, compareObservations} from './생산자.mjs';

const slots = ['A', 'B'];
const encoder = new TextEncoder();

function sourceRef(path, source, text) {
  const start = source.indexOf(text);
  if (start < 0 || source.indexOf(text, start + text.length) >= 0) throw new Error('실험의 원문 위치가 유일하지 않습니다.');
  const startByte = encoder.encode(source.slice(0, start)).length;
  return {path, text, startByte, endByte: startByte + encoder.encode(text).length};
}

export function taxContext(raw) {
  const artifact = JSON.parse(raw), snapshot = artifact.source_snapshot;
  const files = new Map(snapshot.files.map(file => [file.path, file.text]));
  const path = snapshot.entry_path, source = files.get(path);
  if (typeof source !== 'string') throw new Error('실제 실행 원문이 없습니다.');
  const oneLine = prefix => {
    const matches = source.split('\n').filter(line => line.startsWith(prefix));
    if (matches.length !== 1) throw new Error('이 수업의 입력·단위·가정 원문을 확인하세요.');
    return sourceRef(path, source, matches[0]);
  };
  const declaration = prefix => {
    const matches = source.split('\n').filter(line => line.startsWith('    ' + prefix));
    if (matches.length !== 1) throw new Error('이 수업의 입력 선언을 확인하세요.');
    return sourceRef(path, source, matches[0]);
  };
  return {
    inputs: ['세금:셈수 :=', '수요기울기:셈수 :=', '공급기울기:셈수 :='].map(declaration),
    units: [oneLine('// 단위:')],
    assumptions: [oneLine('// 가정:'), oneLine('// 적용범위:')],
    dependencies: [snapshot.root_path, '시장.또니'].map(file => {
      if (!files.has(file)) throw new Error('뿌리·시장 원문을 함께 보존하세요.');
      return {path: file, text: files.get(file), startByte: 0, endByte: encoder.encode(files.get(file)).length};
    }),
  };
}

export function demandFromSource(raw) {
  const snapshot = JSON.parse(raw).source_snapshot;
  const source = snapshot.files.find(file => file.path === snapshot.entry_path)?.text ?? '';
  const matches = ['1', '2', '3'].filter(value => source.split(`수요기울기:셈수 := (${value}.0)`).length === 2);
  if (matches.length !== 1) throw new Error('수요기울기1·2·3의 실제 수업 원문을 사용하세요.');
  return matches[0];
}

export function createTaxReproductionSession({bridge, createPair}) {
  let pair = createPair({runtimeBridge: bridge});
  let busy = false, disposed = false, error = '', viewError = '', phase = 'empty';
  const listeners = new Set();
  function live() { if (disposed) throw new Error('닫힌 두 실험입니다.'); }
  function snapshot() { return {...pair.snapshot(), coursePhase: phase, courseBusy: busy, courseError: error, courseViewError: viewError}; }
  function notify() {
    let failed = '';
    for (const listener of listeners) {
      try { listener(snapshot()); } catch (cause) { failed ||= String(cause.message ?? cause); }
    }
    viewError = failed;
  }
  async function operation(next, action) {
    live(); if (busy) throw new Error('현재 보관·재열기·계산을 마친 뒤 시도하세요.');
    busy = true; phase = next; error = ''; notify();
    try { return await action(); }
    catch (cause) { error = String(cause.message ?? cause); phase = 'failed'; throw cause; }
    finally { busy = false; if (!disposed) notify(); }
  }
  function bind() {
    for (const slot of slots) {
      const raw = pair.snapshot().experiments[slot].sourceProjectText;
      pair.bindContext(slot, taxContext(raw));
    }
  }
  return {
    snapshot,
    subscribe(listener) { live(); listeners.add(listener); notify(); return () => listeners.delete(listener); },
    prepare(sourceFiles) { return operation('preparing', async () => {
      if (pair.snapshot().experiments.A.projectId) throw new Error('새 두 실험은 새 화면에서 시작하세요. 기존 저장 위치를 덮지 않습니다.');
      for (const slot of slots) {
        const raw = await bridge.authoredProjectOperation({operation: 'create', text: JSON.stringify({source_profile: 'v1-core-v25', source_snapshot: {root_path: '뿌리.또니', entry_path: '앱.또니', files: sourceFiles[slot]}, module_name: ''})});
        pair.setSourceProject(slot, raw);
      }
      bind(); phase = 'NOT_PRODUCED'; return snapshot();
    }); },
    changeDemand(slot, value) { return operation('editing', async () => {
      if (!slots.includes(slot) || !['1', '2', '3'].includes(String(value))) throw new Error('실험 A/B와 기울기1·2·3을 고르세요.');
      const raw = pair.snapshot().experiments[slot].sourceProjectText;
      const before = demandFromSource(raw), source_snapshot = structuredClone(JSON.parse(raw).source_snapshot);
      const main = source_snapshot.files.find(file => file.path === source_snapshot.entry_path);
      const needle = `수요기울기:셈수 := (${before}.0)`;
      if (main.text.split(needle).length !== 2) throw new Error('수정 자리를 정확히 찾지 못했습니다.');
      main.text = main.text.replace(needle, `수요기울기:셈수 := (${value}.0)`);
      const next = await bridge.authoredProjectOperation({operation: 'update', text: JSON.stringify({original_json: raw, source_snapshot})});
      pair.setSourceProject(slot, next); bind(); phase = 'NOT_PRODUCED'; return snapshot();
    }); },
    calculate(slot) { return operation('calculating', async () => {
      bind();
      await pair.recompute(slot, async raw => {
        const report = await produceTaxReport(bridge, raw);
        observationTable(report);
        if (report.bogae_projection?.status !== 'ready') throw new Error('거래 그림을 받지 못했습니다.');
        return report;
      });
      phase = 'PRODUCER_RETURNED'; return snapshot();
    }); },
    save() { return operation('saving', async () => { bind(); const receipts = await pair.save(); phase = 'saved'; return receipts; }); },
    open(receipts) { return operation('opening', async () => {
      const candidate = createPair({runtimeBridge: bridge});
      try {
        await candidate.open(receipts);
        live();
        for (const slot of slots) {
          const raw = candidate.snapshot().experiments[slot].sourceProjectText;
          candidate.bindContext(slot, taxContext(raw));
        }
      } catch (error) { candidate.dispose(); throw error; }
      pair.dispose(); pair = candidate;
      phase = 'NOT_PRODUCED'; return snapshot();
    }); },
    compare() {
      live(); const current = pair.snapshot().experiments;
      if (!current.A.report || !current.B.report) throw new Error('A와 B를 각각 명시 계산하세요.');
      return compareObservations(current.A.report, current.B.report);
    },
    dispose() { disposed = true; pair.dispose(); listeners.clear(); },
  };
}
