// Reused public-producer and observation comparison from the fixed E2 R4.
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
