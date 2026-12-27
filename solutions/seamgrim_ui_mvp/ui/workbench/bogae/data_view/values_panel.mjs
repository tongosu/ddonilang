import { uiMessage } from '../../display_locale.js';
import { authoredValues } from './authored_values.mjs';

// 그림이 나온 뒤에만 보이는 "그림에 쓰인 값". 엔진이 그림과 함께 준 줄만 적고, 다시 셈하거나 채우지 않는다.
const rowLimit = 200;

/** 지금 보고 있는 마디의 장면. 마디를 고르지 않았으면 마지막 장면이다. */
export const shownFrame = (run, madi) => (madi === null ? null : run?.frames?.find(frame => frame.tick_id === madi)) ?? run?.frames?.at(-1) ?? null;

/** 분수는 그대로 적고, 크기를 알아보게 어림값을 곁들인다. */
export function cellWords(cell) {
  if (!cell.present) return uiMessage('values.missing');
  if (!cell.exact || cell.exact.d === 1n || !cell.text.includes('/')) return cell.text;
  const short = String(Number(cell.number.toPrecision(5))), parts = /^(-?\d+)(?:\.(\d+))?$/.exec(short);
  // 소수가 분수와 꼭 같을 때만 =로 적는다.
  const same = parts && BigInt(parts[1] + (parts[2] ?? '')) * cell.exact.d === cell.exact.n * 10n ** BigInt(parts[2]?.length ?? 0);
  return `${cell.text} ${same ? '=' : '≈'} ${short}`;
}

const make = (tag, text = '') => Object.assign(document.createElement(tag), { textContent: text });

function tableOf(table) {
  const element = make('table'), head = element.createTHead().insertRow(), body = element.createTBody();
  element.style.cssText = 'border-collapse:collapse;font-variant-numeric:tabular-nums';
  const cell = (row, tag, text, right) => { const made = make(tag, text); made.style.cssText = `padding:4px 12px;border-bottom:1px solid #d9ded8;text-align:${right ? 'right' : 'left'}`; row.append(made); return made; };
  const madi = table.rows.some(row => Number.isSafeInteger(row.madi));
  if (madi) cell(head, 'th', uiMessage('values.madi'), true).scope = 'col';
  for (const column of table.columns) cell(head, 'th', column.name + (column.unit ? ` (${column.unit})` : ''), !column.words).scope = 'col';
  for (const row of table.rows.slice(-rowLimit)) {
    const line = body.insertRow();
    if (madi) cell(line, 'td', String(row.madi ?? ''), true);
    row.cells.forEach((value, index) => cell(line, 'td', cellWords(value), !table.columns[index].words));
  }
  return element;
}

export function mountValuesPanel(before, { readRun, events }) {
  const root = make('details'), summary = make('summary', uiMessage('work.view.raw')), box = make('div');
  root.dataset.testid = 'picture-values'; root.hidden = true;
  summary.dataset.displayKey = 'work.view.raw';
  root.style.cssText = 'flex:0 1 auto;min-height:0;max-height:38%;overflow:auto;padding:8px;box-sizing:border-box';
  box.style.overflowX = 'auto';
  root.append(summary, box); before.before(root);
  let madi = null, drawn = '', known = '';
  function paint() {
    const run = readRun();
    // 그림만 보이게 줄인 수업에서는 예전처럼 이 줄도 감춘다.
    root.style.display = events.dataset.motionSimple === 'true' && events.dataset.developerOpen !== 'true' ? 'none' : '';
    // 접혀 있으면 있는지만 알면 된다. 마디마다 표를 다시 읽지 않는다.
    if (!root.open && known && known === run?.id) return;
    const views = authoredValues(shownFrame(run, madi)?.bogae_projection).views.filter(view => view.tables.some(table => table.rows.length));
    root.hidden = !views.length;
    known = views.length ? run.id : '';
    if (!root.open || !views.length) return;
    const mark = JSON.stringify([run.id, madi, run.frames.length, views.map(view => view.hash), document.documentElement.dataset.displayLocale]);
    if (mark === drawn) return;
    drawn = mark;
    box.replaceChildren(...views.flatMap(view => [
      ...(views.length > 1 && view.name ? [make('p', view.name)] : []),
      ...view.tables.flatMap(table => [...(table.rows.length > rowLimit ? [make('p', uiMessage('values.more', { count: table.rows.length, shown: rowLimit }))] : []), tableOf(table)])]));
  }
  new MutationObserver(paint).observe(events, { attributes: true, attributeFilter: ['data-motion-simple', 'data-developer-open'] });
  root.addEventListener('toggle', paint);
  events.addEventListener('ddn-shown-madi', event => { madi = event.detail.madi; paint(); });
  document.addEventListener('ddn-display-locale-change', paint);
  return { paint };
}
