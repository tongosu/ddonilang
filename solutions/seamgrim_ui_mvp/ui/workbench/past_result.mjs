import { uiMessage } from './display_locale.js';
import { matchOutputLines } from './output_lines.mjs';

// 고친 뒤 다시 돌리면 지난 결과와 지금 결과를 나란히 보인다. 이 창에서 끝난 실행만 견주고, 다시 돌리거나 내보내지 않는다.
// 다르다는 것만 말한다. 고친 곳이 그 까닭이라고 말하지 않는다. 없는 값은 "없음"이라 적고 채우지 않는다.
const runLimit = 10, rowLimit = 8, lineLimit = 3;

const rowsAt = (run, madi) => run.values.rows.filter(row => row.madi === madi);
/** 줄 앞쪽에 이어진 글 칸. 뒤에 견줄 칸 하나는 남긴다. */
const heads = cells => { const end = cells.findIndex(cell => /^-?[\d./]+(?:@.*)?$/u.test(cell.value)); return cells.slice(0, end < 0 ? cells.length - 1 : end).map(cell => cell.value); };
/** 첫 글이 같은 줄들을 가르는 데 앞쪽 글이 몇 칸 필요한지. 두 실행에 같은 수를 써야 같은 줄이 같은 이름이 된다. */
export function headDepths(groups) {
  const depths = new Map();
  for (const rows of groups) {
    const same = new Map();
    for (const { cells } of rows) { const head = heads(cells); if (head.length) same.set(head[0], [...(same.get(head[0]) ?? []), head]); }
    for (const [first, list] of same) {
      let best = 1, most = 0;
      for (let n = 1; n <= Math.max(...list.map(head => head.length)); n++) {
        const count = new Set(list.map(head => JSON.stringify(head.slice(0, n)))).size;
        if (count > most) { most = count; best = n; }
      }
      depths.set(first, Math.max(depths.get(first) ?? 1, best));
    }
  }
  return depths;
}
/** 마디 하나의 값을 이름으로 부른다. 줄이 여럿이면 줄을 가르는 앞쪽 글을 붙이고, 그래도 겹치면 몇 번째인지 붙인다. */
export function valuesAt(run, madi, depths = headDepths([rowsAt(run, madi)]), many = rowsAt(run, madi).length > 1) {
  const rows = rowsAt(run, madi), named = new Map();
  for (const { cells } of rows) {
    const head = many ? heads(cells) : [], used = head.slice(0, depths.get(head[0]) ?? 0);
    const lead = used.length ? used.join(' ') + ' ' : '';
    for (const cell of cells.slice(used.length)) {
      const base = lead + cell.name;
      let name = base, count = 1;
      while (named.has(name)) name = `${base} (${++count})`;
      named.set(name, cell.value + (cell.unit && !cell.value.includes('@') ? '@' + cell.unit : ''));
    }
  }
  return named;
}
const lastMadi = run => run.values.rows.reduce((last, row) => Math.max(last, row.madi), 0);
/** 두 기록이 처음 달라지는 마디. 없으면 null. */
export function firstDifference(before, after) {
  return firstChange(before, after)?.madi ?? null;
}

/** Only compare evidence from the same committed tick, not the last visible row. */
function outputLines(run) {
  if (run.output.text) return run.output.text.split('\n');
  return run.outputMadi?.length === 1 ? [''] : [];
}
export function firstChange(before, after) {
  const runs = [before, after];
  if (runs.some(run => run.values.cut || run.output.cut)) return null;
  const grouped = runs.map(run => {
    const byMadi = new Map();
    const group = madi => {
      if (!byMadi.has(madi)) byMadi.set(madi, { rows: [], lines: [] });
      return byMadi.get(madi);
    };
    for (const row of run.values.rows) group(row.madi).rows.push(row);
    if (!run.output.text && !Array.isArray(run.outputMadi)) return null;
    const lines = outputLines(run);
    if (lines.length && (!Array.isArray(run.outputMadi) || run.outputMadi.length !== lines.length ||
        !run.outputMadi.every(Number.isSafeInteger))) return null;
    lines.forEach((text,i) => group(run.outputMadi[i]).lines.push({ text, line: i+1 }));
    return byMadi;
  });
  if (grouped.includes(null)) return null;
  const ticks = [...new Set(grouped.flatMap(map => [...map.keys()]))].sort((a,b) => a-b);
  for (const madi of ticks) {
    const current = grouped.map(map => map.get(madi) ?? {rows: [], lines: []});
    const rows = current.map(item => item.rows);
    const depths = headDepths(rows), many = rows.some(group => group.length > 1);
    const [a,b] = rows.map(group => valuesAt({values: {rows: group}}, madi, depths, many));
    for (const name of new Set([...a.keys(), ...b.keys()])) {
      if (a.get(name) !== b.get(name))
        return {madi, name, before: a.get(name) ?? null, after: b.get(name) ?? null};
    }
    const [left,right] = current.map(item => item.lines);
    for (let i=0; i<Math.max(left.length,right.length); i++) {
      if (left[i]?.text !== right[i]?.text)
        return {madi, name: {before: left[i]?.line ?? null, line: right[i]?.line ?? null},
          before: left[i]?.text ?? null, after: right[i]?.text ?? null};
    }
  }
  return null;
}
/** 고른 마디의 값을 견준다. 고르지 않으면 마지막으로 내보인 값과 보여준 글을 견준다. */
export function compareRuns(before, after, chosen = null, copies = []) {
  const madi = chosen === null ? [lastMadi(before), lastMadi(after)] : [chosen, chosen], changed = [];
  let same = 0;
  const note = (name, a, b) => { if (a === b) same++; else changed.push({ name, before: a ?? null, after: b ?? null }); };
  const groups = [rowsAt(before, madi[0]), rowsAt(after, madi[1])], depths = headDepths(groups), many = groups.some(rows => rows.length > 1);
  const a = valuesAt(before, madi[0], depths, many), b = valuesAt(after, madi[1], depths, many);
  for (const name of new Set([...b.keys(), ...a.keys()])) note(name, a.get(name), b.get(name));
  // 마디를 고르면 보여준 글은 견주지 않는다. 글이 같아도 나온 마디가 다르면 달라진 것이다.
  const lines = [before, after].map(run => chosen === null ? outputLines(run) : []);
  const matched = matchOutputLines(...[before, after].map((run, side) => ({ lines: lines[side], copy: copies[side], cut: run.output.cut })));
  const when = [before.outputMadi, after.outputMadi], known = when.every(Array.isArray);
  for (const [i, j] of matched) {
    const name = { before: i === null ? null : i + 1, line: j === null ? null : j + 1 };
    if (known && i !== null && j !== null && when[0][i] !== when[1][j]) changed.push({ name, before: lines[0][i], after: lines[1][j], when: [when[0][i], when[1][j]] });
    else note(name, lines[0][i], lines[1][j]);
  }
  const difference = firstChange(before, after);
  return { madi, changed, same, first: difference?.madi ?? null, difference, cut: [before, after].some(run => run.output.cut || run.values.cut),
    whole: JSON.stringify([before.values.rows, before.output.text, known && when[0]]) === JSON.stringify([after.values.rows, after.output.text, known && when[1]]) };
}
/** 바뀐 줄. 줄 수가 달라지면 앞뒤의 같은 줄을 뺀 덩이를 견준다. */
export function changedLines(before, after) {
  const found = [], files = copy => new Map(copy.files.filter(file => file.path !== 'ddn.lock').map(file => [file.path, file.source.split('\n')]));
  const a = files(before), b = files(after);
  for (const path of new Set([...a.keys(), ...b.keys()])) {
    const x = a.get(path) ?? [], y = b.get(path) ?? [];
    let head = 0, tail = 0;
    while (head < Math.min(x.length, y.length) && x[head] === y[head]) head++;
    while (tail < Math.min(x.length, y.length) - head && x.at(-1 - tail) === y.at(-1 - tail)) tail++;
    const old = x.slice(head, x.length - tail), now = y.slice(head, y.length - tail);
    for (let i = 0; i < Math.max(old.length, now.length); i++)
      if (old[i] !== now[i]) found.push({ path, before: old[i]?.trim() ?? null, after: now[i]?.trim() ?? null });
  }
  return found;
}

export function createPastResult({ projectId }) {
  // look: 그림에서 사람이 고른 마디. 새로 돌리면 잊고 마지막부터 보인다.
  let shown = { madi: null, fresh: true }, look = null;
  const history = new Map(), panel = document.createElement('details');
  panel.className = 'past-result';
  panel.dataset.testid = 'past-result';
  panel.open = true;
  panel.hidden = true;
  const make = (tag, ...parts) => { const node = document.createElement(tag); node.append(...parts.filter(part => part != null)); return node; };
  // 출력 줄은 어느 실행에만 있는지 말한다. 짝을 못 찾은 줄을 바뀐 값처럼 보이지 않는다.
  const cell = (value, name, alone, madi) => value === null ? make('i', uiMessage(typeof name === 'object' ? alone : 'past.none'))
    : madi === undefined ? (value === '' ? '“”' : String(value)) : uiMessage('past.shownAt', { text: value === '' ? '“”' : value, madi });
  const lineName = ({ before, line }) => before === null || line === null || before === line ? uiMessage('past.line', { line: line ?? before }) : uiMessage('past.lineMoved', { before, line });
  function paint() {
    const runs = history.get(projectId()) ?? [], after = runs.at(-1);
    const kind = item => JSON.stringify([item.copy.files.filter(file => file.path !== 'ddn.lock').map(file => [file.path, file.source]), item.run.settings.text]);
    const before = after && runs.slice(0, -1).reverse().find(item => kind(item) !== kind(after));
    panel.hidden = !before;
    panel.replaceChildren();
    if (!before) return;
    const chosen = shown.madi ?? (look?.id === projectId() && look.madi !== lastMadi(after.run) ? look.madi : null);
    panel.dataset.fresh = String(shown.fresh);
    const result = compareRuns(before.run, after.run, chosen, [before.copy, after.copy]);
    const several = Math.max(lastMadi(before.run), lastMadi(after.run)) > 0;
    const head = column => { const node = make('th', column); node.scope = 'col'; return node; };
    panel.append(make('summary', uiMessage('past.title')));
    if (!shown.fresh) panel.append(make('p', uiMessage('past.stale')));
    if (result.changed.length) {
      const table = make('table', make('tr', head(uiMessage('past.value')), head(uiMessage(shown.fresh ? 'past.before' : 'past.older')), head(uiMessage(shown.fresh ? 'past.after' : 'past.finished'))));
      for (const row of result.changed.slice(0, rowLimit)) {
        const name = make('th', typeof row.name === 'string' ? row.name : lineName(row.name));
        name.scope = 'row';
        table.append(make('tr', name, make('td', cell(row.before, row.name, 'past.newLine', row.when?.[0])), make('td', cell(row.after, row.name, 'past.goneLine', row.when?.[1]))));
      }
      const wrap = make('div', table);
      wrap.className = 'past-result-table';
      panel.append(wrap);
    }
    const words = [];
    if (chosen !== null) words.push(uiMessage('past.at', { madi: chosen }));
    else if (several) words.push(uiMessage('past.last', { before: result.madi[0], after: result.madi[1] }));
    if (result.difference) {
      const {madi,name,before: earlier,after: later} = result.difference;
      const label = typeof name === 'string' ? name : lineName(name);
      panel.append(make('p', uiMessage('past.first', {madi}), ' ', label, ': ',
        cell(earlier,name,'past.newLine'), ' → ', cell(later,name,'past.goneLine')));
    }
    if (result.changed.length > rowLimit) words.push(uiMessage('past.more', { count: result.changed.length - rowLimit }));
    if (!result.changed.length) words.push(uiMessage(!result.same ? 'past.nothing' : result.whole ? result.cut ? 'past.sameCut' : 'past.same' : chosen !== null ? 'past.sameAt' : 'past.sameLast'));
    else if (result.same) words.push(uiMessage('past.others', { count: result.same }));
    if (result.cut && !(result.whole && !result.changed.length)) words.push(uiMessage('past.cut'));
    if (words.length) panel.append(make('p', words.join(' ')));
    const lines = changedLines(before.copy, after.copy);
    if (lines.length) {
      const list = make('ul', ...lines.slice(0, lineLimit).map(line => make('li',
        line.before === null ? make('i', uiMessage('past.none')) : make('code', line.before), ' → ',
        line.after === null ? make('i', uiMessage('past.none')) : make('code', line.after))));
      if (lines.length > lineLimit) list.append(make('li', uiMessage('past.more', { count: lines.length - lineLimit })));
      panel.append(make('p', uiMessage('past.edited')), list);
    }
    if (before.run.settings.text !== after.run.settings.text)
      panel.append(make('p', uiMessage('past.settings', { before: before.run.settings.text || uiMessage('past.none'), after: after.run.settings.text || uiMessage('past.none') })));
  }
  return { panel, paint,
    /** 막대가 멈춘 마디(마지막이면 null)와, 지금 원문의 결과인지. */
    show(next) {
      if (next.madi === shown.madi && next.fresh === shown.fresh) return;
      shown = next;
      paint();
    },
    /** 장터나 움직임처럼 제 단추를 가진 그림에서 사람이 고른 마디. */
    look(madi) { look = { id: projectId(), madi }; paint(); },
    /** 끝까지 돈 실행만 받는다. 멈춘 실행의 값은 결과로 견주지 않는다. */
    finished(run, copy, id) {
      look = null;
      const runs = history.get(id) ?? [];
      history.set(id, [...runs, { run, copy }].slice(-runLimit));
      paint();
    } };
}
