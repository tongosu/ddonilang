// Reads the data of the views a source asked for (결과표, 흩어진점, 시간선, 막대) out of the engine's own projection.
// Nothing here knows about the screen: no element, size, colour or language. Whatever the engine did not say stays null.
const TABLE_SCHEMA = 'ddn.public_observation_table_projection.v2';
const gcd = (a, b) => b ? gcd(b, a % b) : a < 0n ? -a : a;

/** Exact fraction {n, d} of a cell, or null for text, missing values and numbers the engine itself wrote as approximate. */
export function exactValue(cell, column) {
  if (cell?.status !== 'present' || column.dtype === 'binary64_v1' || column.dtype === 'string') return null;
  const parts = /^(?:나눔수\{(-?\d+)\/([1-9]\d*)\}|(-?\d+)(?:\.(\d+)|\/([1-9]\d*))?(?:@.+)?)$/.exec(String(cell.value_canon ?? ''));
  if (!parts) return null;
  const n = BigInt(parts[1] ?? parts[3] + (parts[4] ?? '')), d = parts[4] ? 10n ** BigInt(parts[4].length) : BigInt(parts[2] ?? parts[5] ?? 1);
  const by = gcd(n, d) || 1n;
  return {n: n / by, d: d / by};
}

function readCell(cell, column) {
  if (cell.status !== 'present') return {present: false, text: null, exact: null, number: null, why: cell.reason ?? cell.status};
  const exact = exactValue(cell, column), unit = column.unit ?? '', full = String(cell.value_text ?? '');
  const number = exact ? Number(exact.n) / Number(exact.d) : column.dtype === 'binary64_v1' && full.trim() !== '' && Number.isFinite(Number(full)) ? Number(full) : null;
  return {present: true, text: unit && full.endsWith(`@${unit}`) ? full.slice(0, -unit.length - 1) : full, exact, number, why: null};
}

function readTable(table) {
  const columns = table.columns.map(column => ({name: column.label ?? column.identity?.name ?? '', unit: column.unit ?? '', words: column.dtype === 'string', dtype: column.dtype, source: column.identity?.source_ref ?? null}));
  const rows = table.rows.map(row => ({madi: row.committed_madi, order: row.display_event_index, cells: row.cells.map((cell, index) => readCell(cell, table.columns[index]))}));
  return {columns, rows};
}

function readView(view, about) {
  const projection = view?.table_projection, made = {...about, form: null, across: null, value: null, joined: false, tables: [], hash: projection?.projection_hash ?? null, problem: null};
  // A drawing of shapes the source made itself is a scene without rows. It is not data, and that is not a fault.
  if (view?.kind === 'scene' && !projection) return {...made, form: 'scene'};
  if (!['scene', 'result_table'].includes(view?.kind) || projection?.schema !== TABLE_SCHEMA || !Array.isArray(projection.tables)) return {...made, problem: 'unsupported'};
  if (projection.presentation_state !== 'ready') return {...made, problem: projection.presentation_state ?? 'unsupported'};
  made.tables = projection.tables.map(readTable);
  if (view.kind === 'result_table') return {...made, form: 'table'};
  const [table] = made.tables;
  if (made.tables.length !== 1 || table.columns.length !== 2) return {...made, problem: 'unsupported'};
  [made.across, made.value] = table.columns;
  // Newer engines name the view. Older ones do not: there only bars take words across, and only a time line joins its dots.
  const named = {scatter: 'dots', polyline: 'line', timeline: 'line', bar: 'bars'}[view.form];
  made.joined = named ? named === 'line' : !made.across.words && (view.elements ?? []).some(item => item.kind === 'polygon' || item.kind === 'segment');
  made.form = named ?? (made.across.words ? 'bars' : made.joined ? 'line' : 'dots');
  return made;
}

/** Every view of the run in the order the source gave them, or {status, code} when the engine has none to show. */
export function authoredValues(projection) {
  if (projection?.schema !== 'ddn.bogae_projection.v2') return {status: 'none', code: null, views: []};
  if (projection.status !== 'ready' || projection.candidates?.length !== 1) return {status: projection.status === 'ready' ? 'choose' : projection.status ?? 'none', code: projection.diagnostic?.code ?? null, views: []};
  const {artifact, label} = projection.candidates[0], relations = artifact?.relations ?? [];
  const views = relations.some(relation => relation.view) ? relations.filter(relation => relation.view).map(relation => readView(relation.view, {id: relation.relation_id, name: relation.authored_name ?? '', role: relation.kind, placement: relation.placement ?? null, madi: relation.resolved_madi ?? artifact.resolved_madi}))
    : [readView(artifact?.view, {id: null, name: label ?? '', role: 'alone', placement: null, madi: artifact?.resolved_madi ?? null})];
  return {status: 'ready', code: null, views};
}
