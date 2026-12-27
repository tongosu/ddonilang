// Sorts what one person knows into what they lived through or saw, and what they were told.
// It never decides whether a claim is true and never fills in how something became known.
import { orderedRows } from '../event_compare/model.mjs';
export const TESTIMONY_LIMIT = 2000;
const SCHEMA = 'ddn.public_observation_table_projection.v2';

/** null: this work has no such rows. {problem}: it has them but they cannot be sorted safely. */
export function buildTestimony(projection, binding, displayCell) {
  if (projection?.schema !== SCHEMA || !Array.isArray(projection.tables) || projection.presentation_state !== 'ready') return null;
  const rows = orderedRows(projection);
  if (!rows) return null;
  const value = (row, name) => {
    const entry = row.cells.get(name);
    return entry?.cell.status === 'present' ? String(displayCell(entry.cell, entry.column)) : null;
  };
  const shapes = [binding.deed, binding.known, binding.telling, binding.truth];
  const picked = {deed: [], known: [], telling: [], truth: []};
  for (const row of rows) {
    const shape = shapes.find(item => item.kind === value(row, binding.kindColumn));
    if (!shape) continue;
    const name = Object.keys(picked)[shapes.indexOf(shape)], columns = shape.values ?? Object.values(shape).slice(1);
    const record = {madi: row.madi, day: value(row, binding.day)};
    if (shape.values) record.values = columns.map(column => [column, value(row, column)]);
    else for (const [key, column] of Object.entries(shape).slice(1)) record[key] = value(row, column);
    picked[name].push(record);
  }
  if (!picked.deed.length || !picked.known.length) return null;
  if (picked.deed.length + picked.known.length + picked.telling.length > TESTIMONY_LIMIT) return {problem: `일과 말이 ${TESTIMONY_LIMIT}개를 넘어 그리지 않았습니다.`};
  const deeds = new Map();
  for (const deed of picked.deed) {
    if (deed.number === null || deed.act === null || deed.who === null) return {problem: '번호나 누가 한 일인지 빠진 일이 있어 나눌 수 없습니다.'};
    if (deeds.has(deed.number)) return {problem: `${deed.number}번째 일이 두 번 적혀 있어 어느 일인지 알 수 없습니다.`};
    deeds.set(deed.number, {...deed, claim: binding.claims.includes(deed.act)});
  }
  const {direct, heard} = binding.ways;
  for (const item of [...picked.known, ...picked.telling]) {
    const deed = deeds.get(item.number);
    if (!deed) return {problem: `적히지 않은 ${item.number ?? '(번호 없음)'}번째 일을 안다고 하는 줄이 있습니다.`};
    if (deed.madi > item.madi) return {problem: `${item.number}번째 일이 일어나기 전에 그 일을 안다고 하는 줄이 있습니다.`};
  }
  const strange = picked.known.find(item => ![...direct, ...heard].includes(item.way));
  if (strange) return {problem: `「${strange.way ?? '빠짐'}」이 본 것인지 들은 것인지 이 보개는 모릅니다.`};
  const days = new Map();
  for (const item of [...picked.truth, ...picked.deed, ...picked.known, ...picked.telling]) if (!days.has(item.madi)) days.set(item.madi, item.day);
  const people = [];
  const meet = name => { if (name && !people.includes(name)) people.push(name); };
  for (const item of picked.known) meet(item.who);
  for (const item of picked.telling) { meet(item.speaker); meet(item.listener); }
  return {...picked, deeds, people, days: [...days].map(([madi, day]) => ({madi, day})).sort((a, b) => a.madi - b.madi)};
}

/** What the person had seen and been told by the end of the given moment. */
export function knownBy(model, binding, person, madi) {
  const by = item => item.madi <= madi, saw = [], told = new Map();
  const claim = number => {
    if (!told.has(number)) told.set(number, {deed: model.deeds.get(number), times: []});
    return told.get(number);
  };
  for (const item of model.known.filter(row => row.who === person && by(row))) {
    const deed = model.deeds.get(item.number), direct = binding.ways.direct.includes(item.way);
    // Someone else's words reach a listener as words, even when the listener was there.
    if (direct && deed.claim && deed.who !== person) claim(item.number).times.push({madi: item.madi, day: item.day, from: deed.who, how: deed.whom === person ? '직접' : '옆에서', first: true});
    else if (direct) saw.push({deed, way: item.way, day: item.day});
    else claim(item.number);
  }
  for (const item of model.telling.filter(row => row.listener === person && by(row) && row.why === '')) {
    claim(item.number).times.push({madi: item.madi, day: item.day, from: item.speaker, how: '', first: item.first === '참'});
  }
  // A memory without a telling row still shows whom the record names, never a guess.
  for (const [number, entry] of told) if (!entry.times.length) {
    const memory = model.known.find(row => row.who === person && row.number === number && by(row));
    entry.times.push({madi: memory.madi, day: memory.day, from: memory.from || '(누구인지 기록에 없음)', how: '', first: true});
  }
  const aware = new Set(model.known.filter(row => row.who === person && by(row)).map(row => row.number));
  return {saw, told: [...told.values()],
    failed: model.telling.filter(row => by(row) && row.why && (row.listener === person || row.speaker === person)),
    unaware: [...model.deeds.values()].filter(deed => by(deed) && !aware.has(deed.number)),
    truth: model.truth.filter(row => row.madi === madi)};
}
