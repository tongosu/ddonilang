import { observationCellDisplay } from '../../authored_bogae_renderer.js';
import { buildEventCompare, compareStates } from './model.mjs';
import { MARKET_BINDING } from './market_binding.mjs';

const element = (tag, text, className) => {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
};
const row = (parent, cells, tag = 'td') => {
  const line = element('tr');
  for (const cell of cells) {
    const box = element(tag);
    if (tag === 'th') box.scope = 'col';
    box.append(cell);
    line.append(box);
  }
  parent.append(line);
  return line;
};
const shown = value => value ? (value.present ? value.text : `(${value.text})`) : '없음';

export function mountEventCompare(runRoot, binding = MARKET_BINDING) {
  const root = element('section', undefined, 'event-compare');
  root.hidden = true;
  root.dataset.testid = 'event-compare';
  root.setAttribute('aria-label', binding.title);
  runRoot.querySelector('[data-temp="output"]').before(root);
  let model = null, selected = 0, runId = null, ledgerButtons = [], compareBox = null;

  const reader = event => name => event.fields[name]?.present ? event.fields[name].text : '';
  function describe(event) {
    const shape = binding.events[event.kind], f = reader(event);
    return {title: shape.title(f), line: shape.line(f), accepted: shape.accepted?.(f) ?? null,
      reason: shape.reason?.(f) ?? '', amount: shape.amount ? f(shape.amount) : '', note: shape.note?.(f) ?? ''};
  }
  const verdict = about => about.accepted === null ? about.note : about.accepted ? '됨' : `거절: ${about.reason || '까닭이 기록에 없음'}`;

  function compareTable(rows) {
    const table = element('table');
    row(table.createTHead(), ['무엇', '앞', '뒤'], 'th');
    const body = table.createTBody();
    for (const item of rows) {
      const line = row(body, [[item.owner, item.name].filter(Boolean).join(' '), shown(item.before), shown(item.after)]);
      line.dataset.changed = String(item.changed);
    }
    return table;
  }
  function drawCompare() {
    const event = model.events[selected], about = describe(event);
    const head = element('div', undefined, 'event-compare-head');
    const back = element('button', '◀ 앞의 일'), next = element('button', '다음 일 ▶');
    for (const [button, step] of [[back, -1], [next, 1]]) {
      button.type = 'button';
      button.disabled = !model.events[selected + step];
      button.dataset.step = String(step);
      button.onclick = () => {
        select(selected + step);
        const same = compareBox.querySelector(`[data-step="${step}"]`);
        (same.disabled ? compareBox.querySelector('[data-step]:enabled') : same)?.focus();
      };
    }
    head.append(back, element('span', `${selected + 1} / ${model.events.length}`), next);
    const title = element('p', undefined, 'event-compare-title');
    title.setAttribute('role', 'status');
    title.append(element('strong', about.title), ` ${about.line}`);
    const result = verdict(about);
    if (result) {
      const mark = element('span', result, 'event-compare-verdict');
      mark.dataset.accepted = String(about.accepted);
      title.append(' ', mark);
    }
    compareBox.replaceChildren(head, title);
    const rows = compareStates(model.events[selected - 1], event);
    if (!rows) {
      compareBox.append(element('p', selected ? '이 실행은 앞이나 뒤의 모습을 내보이지 않아 견줄 수 없습니다.' : '처음 모습입니다. 앞의 모습은 없습니다.'));
      if (event.state.size) compareBox.append(stateTable(event));
      return;
    }
    const changed = rows.filter(item => item.changed), same = rows.filter(item => !item.changed);
    compareBox.append(changed.length ? compareTable(changed) : element('p', '내보인 값 가운데 바뀐 것이 없습니다.'));
    if (same.length) {
      const more = element('details');
      more.append(element('summary', `그대로인 것 ${same.length}가지`), compareTable(same));
      compareBox.append(more);
    }
  }
  function stateTable(event) {
    const table = element('table');
    row(table.createTHead(), ['무엇', '모습'], 'th');
    const body = table.createTBody();
    for (const item of event.state.values()) row(body, [[item.owner, item.name].filter(Boolean).join(' '), shown(item)]);
    return table;
  }
  function select(index) {
    selected = index;
    ledgerButtons.forEach((button, at) => {
      button.setAttribute('aria-pressed', String(at === index));
      button.closest('tr').dataset.selected = String(at === index);
    });
    drawCompare();
  }
  function drawLedger() {
    const box = element('div', undefined, 'event-compare-ledger');
    box.setAttribute('role', 'region');
    box.setAttribute('aria-label', '장부');
    const table = element('table');
    row(table.createTHead(), ['일', '내용', '금액', '결과'], 'th');
    const body = table.createTBody();
    ledgerButtons = model.events.map((event, index) => {
      const about = describe(event), button = element('button', about.title);
      button.type = 'button';
      button.onclick = () => { select(index); compareBox.scrollIntoView({block: 'nearest'}); };
      const line = row(body, [button, about.line, about.amount, verdict(about)]);
      line.dataset.kind = event.kind;
      line.dataset.accepted = String(about.accepted);
      return button;
    });
    box.append(table);
    return box;
  }

  root.addEventListener('click', () => { if (model) root.dispatchEvent(new CustomEvent('ddn-view-madi', { bubbles: true, detail: model.events[selected].madi })); });
  return function show(run) {
    const frame = run?.status === 'completed' && !run.currentEditorDifferent ? run.frames.at(-1) : null;
    const next = frame ? buildEventCompare(frame.public_observation_table_projection, binding, observationCellDisplay) : null;
    if (!next) {
      root.hidden = true;
      root.replaceChildren();
      model = null; runId = null; ledgerButtons = [];
      return;
    }
    // The same finished run may be announced again; keep the reader's place.
    if (run.id === runId) return;
    runId = run.id;
    root.replaceChildren(element('h3', binding.title));
    root.hidden = false;
    if (next.problem) {
      model = null; ledgerButtons = [];
      root.append(element('p', next.problem));
      return;
    }
    model = next;
    compareBox = element('div', undefined, 'event-compare-now');
    root.append(compareBox, element('h4', '장부'), drawLedger());
    if (model.unknown.length) root.append(element('p', `이 보개가 모르는 줄은 그리지 않았습니다: ${model.unknown.join(', ')}`));
    const first = model.events.findIndex(event => event.kind === binding.mainEvent);
    select(Math.max(first, 0));
  };
}
