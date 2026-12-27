// Turns committed public observation rows into named objects moving over the run's
// own moments. Numbers are read only to place marks; shown text stays the engine's.
import { orderedRows } from '../event_compare/model.mjs';
export const MOTION_LIMIT = 5000;
const SCHEMA = 'ddn.public_observation_table_projection.v2';

/** Screen-placement number of a cell, in every form the engine writes: -5@m, 7/2@m/s, 나눔수{5/2}, and binary64 text. */
export function drawable(cell, column) {
  if (column?.dtype === 'binary64_v1') return String(cell.value_text).trim() !== '' && Number.isFinite(Number(cell.value_text)) ? Number(cell.value_text) : null;
  const parts = /^(?:나눔수\{(-?\d+)\/([1-9]\d*)\}|(-?\d+(?:\.\d+)?)(?:\/([1-9]\d*))?(?:@.+)?)$/.exec(String(cell.value_canon ?? ''));
  const value = parts ? Number(parts[1] ?? parts[3]) / Number(parts[2] ?? parts[4] ?? 1) : NaN;
  return Number.isFinite(value) ? value : null;
}

/** null: this work has no such rows. {problem}: it has them but they cannot be drawn safely. */
export function buildMotion(projection, binding, displayCell) {
  if (projection?.schema !== SCHEMA || !Array.isArray(projection.tables) || projection.presentation_state !== 'ready') return null;
  const rows = orderedRows(projection);
  if (!rows) return null;
  const text = (row, name) => {
    const entry = row.cells.get(name);
    return entry?.cell.status === 'present' && entry.column.dtype === 'string' ? entry.cell.value_text : null;
  };
  const field = (row, name) => {
    const entry = row.cells.get(name);
    if (!entry) return null;
    const present = entry.cell.status === 'present', unit = entry.column.unit ?? '';
    // The unit is shown once, in the heading, so the cell keeps only the engine's number text.
    const full = String(present ? displayCell(entry.cell, entry.column) : entry.cell.reason ?? entry.cell.status);
    return {present, text: unit && full.endsWith(`@${unit}`) ? full.slice(0, -unit.length - 1) : full,
      number: present ? drawable(entry.cell, entry.column) : null, unit};
  };
  const moving = rows.filter(row => text(row, binding.kindColumn) === binding.motionKind);
  if (!moving.some(row => row.cells.has(binding.position.x) && row.cells.has(binding.position.y))) return null;
  if (moving.length > MOTION_LIMIT) return {problem: `움직임 줄이 ${MOTION_LIMIT}개를 넘어 그리지 않았습니다.`};
  const {position, velocity} = binding, notes = new Set(), objects = new Map(), moments = new Map();
  const units = {x: new Set(), y: new Set(), vx: new Set(), vy: new Set()};
  for (const row of moving) {
    const name = text(row, binding.object);
    if (name === null) { notes.add('이름이 없는 줄은 그리지 않았습니다.'); continue; }
    const point = {madi: row.madi, time: field(row, binding.time), x: field(row, position.x), y: field(row, position.y),
      vx: field(row, velocity.x), vy: field(row, velocity.y), extra: binding.extra.map(key => field(row, key))};
    for (const axis of Object.keys(units)) if (point[axis]) units[axis].add(point[axis].unit);
    if (!objects.has(name)) objects.set(name, {name, still: binding.still.includes(name), points: new Map()});
    const points = objects.get(name).points;
    if (points.has(row.madi)) return {problem: `한 순간에 「${name}」의 줄이 둘이라 어느 자리인지 알 수 없습니다.`};
    points.set(row.madi, point);
    const known = moments.get(row.madi);
    if (known && point.time && known.time !== point.time.text) return {problem: `한 마디에 「${binding.time}」이 둘이라 같은 순간인지 알 수 없습니다.`};
    if (!known) moments.set(row.madi, {madi: row.madi, time: point.time?.text, text: point.time?.present ? [point.time.text, point.time.unit].filter(Boolean).join(' ') : `${row.madi + 1}번째 마디`});
  }
  const one = set => set.size === 1 ? [...set][0] : null;
  const unit = one(units.x);
  if (unit === null || unit !== one(units.y)) return {problem: `「${position.x}」과 「${position.y}」의 단위가 같지 않아 한 그림에 놓을 수 없습니다.`};
  const placed = point => point.x?.number != null && point.y?.number != null;
  if (![...objects.values()].some(object => [...object.points.values()].some(placed))) return {problem: '자리를 수로 읽을 수 있는 줄이 없습니다.'};
  // An arrow is a displacement: only a speed in "position unit per second" can be laid on the picture.
  const arrows = unit !== '' && one(units.vx) === `${unit}/s` && one(units.vy) === `${unit}/s`;
  if (!arrows && units.vx.size) notes.add('자리와 빠르기의 단위가 맞지 않아 빠르기 화살표를 그리지 않았습니다.');
  for (const object of objects.values()) for (const point of object.points.values()) {
    point.placed = placed(point);
    point.arrow = arrows && point.placed && point.vx?.number != null && point.vy?.number != null && (point.vx.number !== 0 || point.vy.number !== 0);
    if (!point.placed) notes.add(`「${object.name}」의 자리가 없는 순간은 비워 두었습니다.`);
  }
  const events = rows.filter(row => text(row, binding.kindColumn) === binding.eventKind).map(row => ({madi: row.madi,
    who: text(row, binding.event.who) ?? '', what: text(row, binding.event.what) ?? '', why: text(row, binding.event.why) ?? ''}))
    .filter(event => moments.has(event.madi));
  return {unit, speedUnit: one(units.vx) === one(units.vy) ? one(units.vx) ?? '' : '', arrows, events, notes: [...notes], objects: [...objects.values()],
    moments: [...moments.values()].sort((a, b) => a.madi - b.madi)};
}

/** Runs of consecutive moments at which the object has a position. Gaps are never bridged. */
export function segments(object, moments) {
  const runs = [];
  let open = null;
  for (const {madi} of moments) {
    const point = object.points.get(madi);
    if (!point?.placed) { open = null; continue; }
    if (!open) runs.push(open = []);
    open.push(point);
  }
  return runs;
}
