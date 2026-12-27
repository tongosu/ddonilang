const slots = ['A', 'B'];

export async function produceTaxReport(bridge, authoredArtifactText) {
  const source = JSON.parse(await bridge.authoredProjectOperation({
    operation: 'source_project', text: authoredArtifactText,
  }));
  const prepared = await bridge.prepareProjectLink(source, '', true, false);
  return bridge.runSummaryWithSourceProfile({
    sourceText: prepared.linked_execution_source,
    sourcePath: prepared.target_path,
    requestedTicks: 1,
    sourceProfileIdentity: 'v1-core-v25',
    authoredArtifactText,
  });
}

export function observationTable(report) {
  const projection = report?.public_observation_table_projection;
  if (projection?.schema !== 'ddn.public_observation_table_projection.v2'
      || projection.run?.status !== 'completed' || projection.presentation_state !== 'ready'
      || projection.tables?.length !== 1 || projection.tables[0].rows?.length !== 1) {
    throw new Error('완료된 한 마디의 관찰 표를 받지 못했습니다.');
  }
  const table = projection.tables[0];
  if (table.columns.length !== table.rows[0].cells.length) throw new Error('관찰 열과 값의 개수가 다릅니다.');
  return table;
}

export function compareObservations(left, right) {
  const a = observationTable(left), b = observationTable(right);
  const signature = table => JSON.stringify(table.columns.map(column => ({
    identity: column.identity, dtype: column.dtype, unit: column.unit, format: column.format,
  })));
  if (signature(a) !== signature(b)) throw new Error('관찰 이름·원문 위치·자료형·단위가 달라 자동 비교하지 않습니다.');
  return a.columns.map((column, index) => {
    const ac = a.rows[0].cells[index], bc = b.rows[0].cells[index];
    return {
      column, A: ac, B: bc,
      comparison: ac.status !== 'present' || bc.status !== 'present'
        || typeof ac.value_canon !== 'string' || typeof bc.value_canon !== 'string' ? 'not-comparable'
        : ac.value_canon === bc.value_canon ? 'same' : 'different',
    };
  });
}

export function createTaxPairController({bridge, artifacts, produce = produceTaxReport}) {
  const state = Object.fromEntries(slots.map(slot => [slot, {
    artifact: artifacts[slot], demand: slot === 'A' ? '1' : '3', version: 0,
    phase: 'NOT_PRODUCED', report: null, error: '',
  }]));
  if (JSON.parse(artifacts.A).authored_identity.logical_dependency_id
      === JSON.parse(artifacts.B).authored_identity.logical_dependency_id) {
    throw new Error('두 실험의 작품 정체가 같아 원본을 분리할 수 없습니다.');
  }
  let disposed = false;
  const listeners = new Set();
  const snapshot = () => structuredClone(state);
  const notify = () => { if (!disposed) for (const listener of listeners) listener(snapshot()); };
  const current = (slot, version) => !disposed && state[slot].version === version;
  const lookup = slot => {
    if (disposed || !slots.includes(slot)) throw new Error('열려 있는 실험을 선택하세요.');
    return state[slot];
  };
  return {
    snapshot,
    subscribe(listener) { listeners.add(listener); listener(snapshot()); return () => listeners.delete(listener); },
    async changeDemand(slot, value) {
      const item = lookup(slot);
      if (!['1', '2', '3'].includes(String(value))) throw new Error('이 수업의 기울기는 1, 2, 3 중에서 고릅니다.');
      const version = ++item.version;
      item.report = null; item.error = ''; item.phase = 'EDITING'; notify();
      try {
        const source_snapshot = structuredClone(JSON.parse(item.artifact).source_snapshot);
        const main = source_snapshot.files.find(file => file.path === 'main.ddn');
        const before = `수요기울기:나눔수 := (${item.demand}.0)`;
        if (!main || main.text.split(before).length !== 2) throw new Error('이 수업의 수정 자리를 정확히 찾지 못했습니다.');
        main.text = main.text.replace(before, `수요기울기:나눔수 := (${value}.0)`);
        const artifact = await bridge.authoredProjectOperation({operation: 'update',
          text: JSON.stringify({original_json: item.artifact, source_snapshot})});
        if (!current(slot, version)) return false;
        item.artifact = artifact; item.demand = String(value); item.phase = 'NOT_PRODUCED';
      } catch (error) {
        if (!current(slot, version)) return false;
        item.phase = 'FAILED'; item.error = String(error.message ?? error);
      }
      notify(); return item.phase === 'NOT_PRODUCED';
    },
    async calculate(slot) {
      const item = lookup(slot);
      if (item.phase === 'EDITING') throw new Error('원문 수정을 마친 뒤 계산하세요.');
      const version = ++item.version, artifact = item.artifact;
      item.report = null; item.error = ''; item.phase = 'CALCULATING'; notify();
      try {
        const report = await produce(bridge, artifact);
        if (!current(slot, version)) return false;
        observationTable(report);
        if (report.bogae_projection?.status !== 'ready') throw new Error('DDN의 거래 그림을 받지 못했습니다.');
        item.report = structuredClone(report); item.phase = 'PRODUCER_RETURNED';
      } catch (error) {
        if (!current(slot, version)) return false;
        item.phase = 'FAILED'; item.error = String(error.message ?? error);
      }
      notify(); return item.phase === 'PRODUCER_RETURNED';
    },
    dispose() { disposed = true; for (const slot of slots) state[slot].version++; listeners.clear(); },
  };
}
