// Groups committed public observation rows into events and the state shown after
// each event. It compares cell text only: no arithmetic, inference or filling-in.
export const EVENT_COMPARE_LIMIT = 2000;
const SCHEMA = 'ddn.public_observation_table_projection.v2';

export function orderedRows(projection) {
  const rows = [];
  for (const table of projection.tables) {
    if (!Array.isArray(table.columns) || !Array.isArray(table.rows)) return null;
    for (const row of table.rows) {
      if (!Array.isArray(row.cells) || row.cells.length !== table.columns.length
        || !Number.isSafeInteger(row.committed_madi) || !Number.isSafeInteger(row.display_event_index)) return null;
      const cells = new Map();
      table.columns.forEach((column, index) => cells.set(column.identity?.name ?? column.label, {cell: row.cells[index], column}));
      rows.push({madi: row.committed_madi, index: row.display_event_index, cells});
    }
  }
  return rows.sort((a, b) => a.madi - b.madi || a.index - b.index);
}

/** null: this work has no such rows. {problem}: it has them but they cannot be shown safely. */
export function buildEventCompare(projection, binding, displayCell) {
  if (projection?.schema !== SCHEMA || !Array.isArray(projection.tables)) return null;
  if (projection.presentation_state !== 'ready') return null;
  const rows = orderedRows(projection);
  if (!rows) return null;
  const kindOf = row => {
    const entry = row.cells.get(binding.kindColumn);
    return entry?.cell.status === 'present' && entry.column.dtype === 'string' ? entry.cell.value_text : null;
  };
  if (!rows.some(row => kindOf(row) === binding.mainEvent)
    && !rows.some(row => binding.events[kindOf(row)]?.alone)) return null;
  const field = (row, name) => {
    const entry = row.cells.get(name);
    if (!entry) return null;
    const present = entry.cell.status === 'present';
    return {present, text: String(present ? displayCell(entry.cell, entry.column) : entry.cell.reason ?? entry.cell.status),
      canon: present ? String(entry.cell.value_canon) : null, unit: entry.column.unit ?? ''};
  };
  const events = [], unknown = new Set();
  for (const row of rows) {
    const kind = kindOf(row);
    if (binding.events[kind]) {
      const names = [...row.cells.keys()].filter(name => name !== binding.kindColumn);
      events.push({kind, madi: row.madi, fields: Object.fromEntries(names.map(name => [name, field(row, name)])), state: new Map()});
    } else if (binding.states[kind]) {
      const event = events.at(-1), shape = binding.states[kind];
      if (!event) return {problem: `「${kind}」 줄이 일보다 먼저 나와서 어느 일의 뒤인지 알 수 없습니다.`};
      const owner = shape.key.map(name => field(row, name)?.text ?? '').join(' · ');
      for (const name of shape.values) {
        const value = field(row, name);
        if (!value) continue;
        const key = JSON.stringify([kind, ...shape.key.map(part => field(row, part)?.text ?? ''), name]);
        if (event.state.has(key)) return {problem: `한 일 뒤에 「${owner}」의 ${name}이 두 번 나와서 앞뒤를 견줄 수 없습니다.`};
        event.state.set(key, {group: kind, owner, name, ...value});
      }
    } else if (!binding.ignored.includes(kind)) unknown.add(kind ?? '(이름 없음)');
  }
  // A single value carried by the event row itself, such as the cash box.
  for (const event of events) for (const name of binding.eventStates) {
    const value = event.fields[name];
    if (value && event.state.size) event.state.set(JSON.stringify(['', name, '']), {group: '', owner: name, name: '', ...value});
  }
  if (events.length > EVENT_COMPARE_LIMIT) return {problem: `일이 ${EVENT_COMPARE_LIMIT}개를 넘어 그리지 않았습니다.`};
  return {events, unknown: [...unknown]};
}

/** Rows that exist on either side. A side the run did not supply stays null. */
export function compareStates(before, after) {
  if (!before?.state.size || !after?.state.size) return null;
  const rows = [];
  for (const key of new Set([...after.state.keys(), ...before.state.keys()])) {
    const a = before.state.get(key) ?? null, b = after.state.get(key) ?? null, row = b ?? a;
    rows.push({group: row.group, owner: row.owner, name: row.name, before: a, after: b,
      changed: !a || !b || a.present !== b.present || a.canon !== b.canon || a.unit !== b.unit || a.text !== b.text});
  }
  return rows;
}
