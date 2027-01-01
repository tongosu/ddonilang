// Presentation of existing Rust tables only. No joins, type or identity issuance.
export function committedObservationRows(frame) {
  const state=frame?.wasm_state;
  const delta=state?.observation_delta;
  const partial=state?.schema==='ddn.step-delta.candidate.v1'
      && delta?.schema==='ddn.observation-delta.candidate.v1'
      && delta.committed_madi===frame.madi && state.state_hash===frame.state_hash
      && delta.full_projection_hash && delta.run;
  const projection=partial ? delta : state?.public_observation_table_projection;
  if ((!partial && projection?.schema!=='ddn.public_observation_table_projection.v2')
      || projection.presentation_state!=='ready' || !Array.isArray(projection.tables)) return [];
  return projection.tables.flatMap(table=>{
    if (!Array.isArray(table.columns)||!Array.isArray(table.rows)) return [];
    return table.rows.filter(row=>row.state_hash===frame.state_hash
      && row.committed_madi===frame.madi && Array.isArray(row.cells)
      && row.cells.length===table.columns.length).map(row=>({
        columns:table.columns,cells:row.cells,
        source_trace_hash:projection.source_trace_hash,
        projection_hash:partial ? delta.full_projection_hash : projection.projection_hash,
        run:projection.run,committed_madi:row.committed_madi,state_hash:row.state_hash,
      }));
  });
}
