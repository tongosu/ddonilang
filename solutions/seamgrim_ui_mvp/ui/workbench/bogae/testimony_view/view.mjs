import { observationCellDisplay } from '../../authored_bogae_renderer.js';
import { buildTestimony, knownBy } from './model.mjs';
import { VILLAGE_BINDING } from './village_binding.mjs';

const element = (tag, text, className) => {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
};

export function mountTestimonyView(runRoot, binding = VILLAGE_BINDING) {
  const root = element('section', undefined, 'testimony-view');
  root.hidden = true;
  root.dataset.testid = 'testimony-view';
  root.setAttribute('aria-label', binding.title);
  runRoot.querySelector('[data-temp="output"]').before(root);
  let model = null, runId = null, person = '', at = 0, parts = null;

  const dayText = day => `${day}일`;
  const act = deed => [deed.who, deed.whom && `→ ${deed.whom}`, deed.act, deed.claim ? `「${deed.what}」` : deed.what].filter(Boolean).join(' ');
  function card(lines, badge) {
    const item = element('li');
    if (badge) item.append(element('span', badge, 'testimony-badge'));
    for (const line of lines) if (line) item.append(line instanceof Node ? line : element('p', line));
    return item;
  }
  function column(name, items, empty) {
    const box = element('section', undefined, 'testimony-column');
    box.append(element('h4', name));
    if (items.length) {
      const list = element('ul');
      list.append(...items);
      box.append(list);
    } else box.append(element('p', empty, 'testimony-empty'));
    return box;
  }
  function draw() {
    const {madi, day} = model.days[at], mind = knownBy(model, binding, person, madi);
    parts.people.forEach(button => button.setAttribute('aria-pressed', String(button.textContent === person)));
    parts.now.textContent = `${dayText(day)} 저녁까지 (${at + 1} / ${model.days.length})`;
    parts.back.disabled = at === 0;
    parts.next.disabled = at === model.days.length - 1;
    const told = mind.told.map(({deed, times}) => {
      const words = element('blockquote', deed.claim ? deed.what : act(deed));
      const routes = element('ul', undefined, 'testimony-routes');
      times.forEach((time, index) => routes.append(element('li', `${dayText(time.day)} ${time.from}에게서${time.how ? ` ${time.how} 들음` : ''}${index && !time.first ? ' — 이미 아는 말' : ''}`)));
      return card([words, deed.claim ? `처음 말한 사람: ${deed.who}` : '', routes]);
    });
    const saw = mind.saw.map(({deed, way, day: when}) => card([`${dayText(when)} ${act(deed)}`, deed.why ? `안 됨: ${deed.why}` : ''], way));
    parts.pair.replaceChildren(column('들은 말', told, '아직 들은 말이 없습니다.'), column('겪거나 본 일', saw, '아직 겪거나 본 일이 없습니다.'));
    const more = [];
    if (mind.failed.length) {
      const list = element('ul');
      for (const item of mind.failed) list.append(element('li', `${dayText(item.day)} ${item.speaker} → ${item.listener}: ${item.why}`));
      more.push(element('h4', '전하지 못한 말'), list);
    }
    parts.failed.replaceChildren(...more);
    const list = element('ul');
    for (const row of mind.truth) list.append(element('li', row.values.map(([name, value]) => `${name} ${value === null ? '(기록에 없음)' : value || '없음'}`).join(', ')));
    for (const deed of mind.unaware) list.append(element('li', `${dayText(deed.day)} ${act(deed)}${deed.why ? ` (안 됨: ${deed.why})` : ''} — ${person}의 기억에 없음`));
    parts.world.replaceChildren(element('summary', '이야기 밖에서 보기: 실제 모습과 이 사람이 모르는 일'), list);
  }
  function build() {
    const people = element('div', undefined, 'testimony-people');
    people.setAttribute('role', 'group');
    people.setAttribute('aria-label', '누구의 기억');
    const buttons = model.people.map(name => {
      const button = element('button', name);
      button.type = 'button';
      button.onclick = () => { person = name; draw(); };
      return button;
    });
    people.append(...buttons);
    const head = element('div', undefined, 'testimony-head'), back = element('button', '◀ 앞날'), next = element('button', '다음날 ▶'), now = element('output');
    back.type = next.type = 'button';
    back.dataset.step = '-1'; next.dataset.step = '1';
    back.onclick = () => { at -= 1; draw(); if (back.disabled) next.focus(); };
    next.onclick = () => { at += 1; draw(); if (next.disabled) back.focus(); };
    head.append(back, now, next);
    parts = {people: buttons, now, back, next, pair: element('div', undefined, 'testimony-pair'), failed: element('div'), world: element('details')};
    root.replaceChildren(element('h3', binding.title), people, head, parts.pair,
      element('p', '말이 오간 것은 일어난 일입니다. 말의 내용이 맞는지는 이 보개가 정하지 않습니다.', 'testimony-note'), parts.failed, parts.world);
  }

  root.addEventListener('click', () => { if (model) root.dispatchEvent(new CustomEvent('ddn-view-madi', { bubbles: true, detail: model.days[at].madi })); });
  return function show(run) {
    const frame = run?.status === 'completed' && !run.currentEditorDifferent ? run.frames.at(-1) : null;
    const next = frame ? buildTestimony(frame.public_observation_table_projection, binding, observationCellDisplay) : null;
    if (!next) {
      root.hidden = true;
      root.replaceChildren();
      model = null; runId = null; parts = null;
      return;
    }
    if (run.id === runId) return;
    runId = run.id;
    root.hidden = false;
    if (next.problem) {
      model = null;
      root.replaceChildren(element('h3', binding.title), element('p', next.problem));
      return;
    }
    model = next;
    at = model.days.length - 1;
    // Open on someone who has both sides to compare, if the story has one.
    person = model.people.find(name => { const mind = knownBy(model, binding, name, model.days[at].madi); return mind.saw.length && mind.told.length; }) ?? model.people[0];
    build();
    draw();
  };
}
