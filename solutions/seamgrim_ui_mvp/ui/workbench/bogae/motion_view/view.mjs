import { observationCellDisplay } from '../../authored_bogae_renderer.js';
import { buildMotion, segments } from './model.mjs';
import { HARBOR_BINDING } from './harbor_binding.mjs';

const element = (tag, text, className) => {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
};
const shape = (tag, attributes, className) => {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  if (className) node.setAttribute('class', className);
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
const pair = (a, b) => !a && !b ? '없음' : `${shown(a)}, ${shown(b)}`;
const heading = (names, unit) => `${names.x}, ${names.y}${unit ? ` (${unit})` : ''}`;
const SERIES = 3;
const EDGE = {left: 38, right: 16, top: 22, bottom: 34};

function stepFor(span) {
  const rough = span / 5, power = 10 ** Math.floor(Math.log10(rough));
  return [1, 2, 5, 10].map(n => n * power).find(step => step >= rough);
}

export function mountMotionView(runRoot, binding = HARBOR_BINDING) {
  const root = element('section', undefined, 'motion-view');
  root.hidden = true;
  root.dataset.testid = 'motion-view';
  root.setAttribute('aria-label', binding.title);
  runRoot.querySelector('[data-temp="output"]').before(root);
  let model = null, runId = null, at = 0, parts = null, drawnWidth = 0;

  const colorOf = object => {
    const index = model.objects.filter(item => !item.still).indexOf(object);
    return object.still || index >= SERIES ? 'var(--muted,#667064)' : `var(--motion-${index + 1})`;
  };
  const mark = (object, x, y) => object.still
    ? shape('path', {d: `M${x} ${y - 9}L${x + 9} ${y}L${x} ${y + 9}L${x - 9} ${y}Z`}, 'motion-still')
    : shape('circle', {cx: x, cy: y, r: 6, fill: colorOf(object)}, 'motion-now');
  function swatch(object) {
    const box = shape('svg', {width: 20, height: 20, viewBox: '0 0 20 20', 'aria-hidden': 'true'});
    box.append(mark(object, 10, 10));
    return box;
  }

  function draw() {
    const width = Math.floor(parts.picture.clientWidth);
    if (!width) return;
    drawnWidth = width;
    const points = model.objects.flatMap(object => [...object.points.values()].filter(point => point.placed));
    const xs = points.flatMap(p => p.arrow ? [p.x.number, p.x.number + p.vx.number] : [p.x.number]);
    const ys = points.flatMap(p => p.arrow ? [p.y.number, p.y.number + p.vy.number] : [p.y.number]);
    let [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const room = Math.max(x1 - x0, y1 - y0, 1e-9) * .06;
    x0 -= room; x1 += room; y0 -= room; y1 += room;
    // One length on the picture means the same distance in both directions.
    const inner = width - EDGE.left - EDGE.right, limit = 340;
    const scale = Math.min(inner / (x1 - x0), limit / (y1 - y0));
    const extra = (inner / scale - (x1 - x0)) / 2;
    x0 -= extra; x1 += extra;
    const plot = Math.max((y1 - y0) * scale, 120), lift = (plot / scale - (y1 - y0)) / 2;
    y0 -= lift; y1 += lift;
    const height = plot + EDGE.top + EDGE.bottom;
    const X = value => EDGE.left + (value - x0) * scale, Y = value => EDGE.top + (y1 - value) * scale;
    const svg = shape('svg', {width, height, viewBox: `0 0 ${width} ${height}`, role: 'img'});
    svg.setAttribute('aria-label', `${model.moments[at].text}의 자리 그림. 값은 아래 표에 있습니다.`);
    const step = stepFor(Math.max(x1 - x0, (y1 - y0)));
    const label = value => String(Number(value.toPrecision(6)));
    for (let n = Math.ceil(x0 / step); n * step <= x1; n++) {
      svg.append(shape('path', {d: `M${X(n * step)} ${EDGE.top}V${EDGE.top + plot}`}, 'motion-grid'));
      const tick = shape('text', {x: X(n * step), y: EDGE.top + plot + 15, 'text-anchor': 'middle'}, 'motion-tick');
      tick.textContent = label(n * step); svg.append(tick);
    }
    for (let n = Math.ceil(y0 / step); n * step <= y1; n++) {
      svg.append(shape('path', {d: `M${EDGE.left} ${Y(n * step)}H${width - EDGE.right}`}, 'motion-grid'));
      const tick = shape('text', {x: EDGE.left - 6, y: Y(n * step) + 4, 'text-anchor': 'end'}, 'motion-tick');
      tick.textContent = label(n * step); svg.append(tick);
    }
    const unit = model.unit || '단위 없음';
    const across = shape('text', {x: width - EDGE.right, y: height - 4, 'text-anchor': 'end'}, 'motion-axis');
    across.textContent = `${binding.position.x} (${unit}) →`;
    const up = shape('text', {x: 4, y: 13}, 'motion-axis');
    up.textContent = `↑ ${binding.position.y} (${unit})`;
    svg.append(across, up);

    const madi = model.moments[at].madi, line = run => 'M' + run.map(p => `${X(p.x.number)} ${Y(p.y.number)}`).join('L');
    for (const object of model.objects.filter(item => !item.still)) for (const run of segments(object, model.moments)) {
      const past = run.filter(p => p.madi <= madi), later = run.filter(p => p.madi >= madi), stroke = colorOf(object);
      if (later.length > 1) svg.append(shape('path', {d: line(later), stroke}, 'motion-path motion-later'));
      if (past.length > 1) svg.append(shape('path', {d: line(past), stroke}, 'motion-path'));
      for (const p of run) svg.append(shape('circle', {cx: X(p.x.number), cy: Y(p.y.number), r: 2.5, fill: stroke}, p.madi > madi ? 'motion-sample motion-later' : 'motion-sample'));
    }
    const places = new Map();
    for (const object of [...model.objects].sort((a, b) => Number(b.still) - Number(a.still))) {
      const p = object.points.get(madi);
      if (!p?.placed) continue;
      const x = X(p.x.number), y = Y(p.y.number);
      if (p.arrow) {
        const tx = X(p.x.number + p.vx.number), ty = Y(p.y.number + p.vy.number), angle = Math.atan2(ty - y, tx - x);
        const wing = turn => `${tx - 9 * Math.cos(angle + turn)} ${ty - 9 * Math.sin(angle + turn)}`;
        svg.append(shape('path', {d: `M${x} ${y}L${tx} ${ty}M${wing(.45)}L${tx} ${ty}L${wing(-.45)}`}, 'motion-arrow'));
      }
      const now = mark(object, x, y);
      now.dataset.object = object.name;
      svg.append(now);
      const key = `${p.x.text}|${p.y.text}`;
      if (!places.has(key)) places.set(key, {x, y, names: []});
      places.get(key).names.push(object.name);
    }
    // Objects at one place share one label; nearby labels step upward instead of overlapping.
    const taken = [];
    for (const place of [...places.values()].sort((a, b) => b.y - a.y)) {
      const name = shape('text', {}, 'motion-name');
      name.textContent = place.names.join(', ');
      svg.append(name);
      const size = name.textContent.length * 13, end = place.x + 12 + size > width;
      let top = place.y - 12;
      while (taken.some(t => Math.abs(t.top - top) < 17 && Math.abs(t.x - place.x) < Math.max(size, t.size) + 12)) top -= 17;
      if (top < 14) { top = place.y + 24; while (taken.some(t => Math.abs(t.top - top) < 17 && Math.abs(t.x - place.x) < Math.max(size, t.size) + 12)) top += 17; }
      taken.push({top, x: place.x, size});
      name.setAttribute('x', end ? place.x - 10 : place.x + 10); name.setAttribute('y', top);
      if (end) name.setAttribute('text-anchor', 'end');
    }
    const nearest = event => {
      const box = svg.getBoundingClientRect(), px = event.clientX - box.left, py = event.clientY - box.top;
      let best = null, far = 28;
      for (const object of model.objects) if (!object.still) for (const p of object.points.values()) if (p.placed) {
        const away = Math.hypot(X(p.x.number) - px, Y(p.y.number) - py);
        if (away < far) { far = away; best = {object, p}; }
      }
      return best;
    };
    const tip = element('p', undefined, 'motion-tip');
    tip.hidden = true;
    svg.addEventListener('pointermove', event => {
      const hit = nearest(event);
      tip.hidden = !hit || event.pointerType === 'touch';
      if (!hit) return;
      tip.textContent = `${hit.object.name} · ${model.moments.find(moment => moment.madi === hit.p.madi).text} · (${pair(hit.p.x, hit.p.y)})${model.unit && ` ${model.unit}`}`;
      const left = X(hit.p.x.number);
      tip.style.top = `${Y(hit.p.y.number) + 14}px`;
      tip.style.left = `${Math.max(0, Math.min(left, width - tip.offsetWidth))}px`;
    });
    svg.addEventListener('pointerleave', () => { tip.hidden = true; });
    svg.addEventListener('click', event => {
      const hit = nearest(event);
      if (hit) select(model.moments.findIndex(moment => moment.madi === hit.p.madi));
    });
    parts.picture.replaceChildren(svg, tip);
  }

  function drawTable() {
    const table = element('table'), madi = model.moments[at].madi;
    row(table.createTHead(), ['이름', heading(binding.position, model.unit), heading(binding.velocity, model.speedUnit), ...binding.extra], 'th');
    const body = table.createTBody();
    for (const object of model.objects) {
      const p = object.points.get(madi), name = element('span', undefined, 'motion-key');
      name.append(swatch(object), object.name);
      const line = row(body, p ? [name, pair(p.x, p.y), pair(p.vx, p.vy), ...p.extra.map(value => value ? shown(value) : '')] : [name, '이 순간의 줄이 없음', '', ...binding.extra.map(() => '')]);
      line.dataset.object = object.name;
    }
    parts.values.replaceChildren(table);
  }
  function select(index) {
    at = index;
    const moment = model.moments[at];
    parts.slider.value = String(at);
    parts.slider.setAttribute('aria-valuetext', moment.text);
    parts.now.textContent = `${moment.text} (${at + 1} / ${model.moments.length})`;
    parts.back.disabled = at === 0;
    parts.next.disabled = at === model.moments.length - 1;
    const here = model.events.filter(event => event.madi === moment.madi);
    parts.event.textContent = here.map(event => `${event.who} ${event.what}: ${event.why}`).join(' / ') || '이 순간에 적힌 사건이 없습니다.';
    parts.jumps.forEach(({button, madi}) => button.setAttribute('aria-pressed', String(madi === moment.madi)));
    draw(); drawTable();
  }
  function build() {
    const head = element('div', undefined, 'motion-head');
    const back = element('button', '◀ 앞'), next = element('button', '다음 ▶'), slider = element('input'), now = element('output');
    back.type = next.type = 'button';
    back.dataset.step = '-1'; next.dataset.step = '1';
    back.onclick = () => { select(at - 1); if (back.disabled) next.focus(); };
    next.onclick = () => { select(at + 1); if (next.disabled) back.focus(); };
    slider.type = 'range'; slider.min = '0'; slider.max = String(model.moments.length - 1); slider.step = '1';
    slider.setAttribute('aria-label', '볼 순간');
    slider.oninput = () => select(Number(slider.value));
    head.append(back, slider, next, now);
    const picture = element('div', undefined, 'motion-picture'), event = element('p', undefined, 'motion-event'), values = element('div', undefined, 'motion-values');
    event.setAttribute('role', 'status');
    const legend = element('p', [model.arrows ? '화살표: 지금 빠르기로 1초 동안 갈 거리.' : '', '흐린 선: 지금 뒤의 기록.'].filter(Boolean).join(' '), 'motion-legend');
    const jumps = [], ledger = element('div');
    if (model.events.length) {
      const table = element('table');
      row(table.createTHead(), ['때', '누구', '무엇', '까닭'], 'th');
      const body = table.createTBody();
      for (const item of model.events) {
        const index = model.moments.findIndex(moment => moment.madi === item.madi), button = element('button', model.moments[index].text);
        button.type = 'button';
        button.onclick = () => { select(index); picture.scrollIntoView({block: 'nearest'}); };
        jumps.push({button, madi: item.madi});
        row(body, [button, item.who, item.what, item.why]);
      }
      ledger.append(element('h4', '사건'), table);
      ledger.className = 'motion-events';
    }
    parts = {picture, event, values, slider, now, back, next, jumps};
    root.replaceChildren(element('h3', binding.title), head, picture, legend, event, values, ledger,
      ...model.notes.map(note => element('p', note)));
  }
  // The panel may be laid out only after the run ends, for example on a phone.
  new ResizeObserver(() => requestAnimationFrame(() => {
    if (model && parts.picture.clientWidth && Math.floor(parts.picture.clientWidth) !== drawnWidth) draw();
  })).observe(root);

  for (const kind of ['click', 'input']) root.addEventListener(kind, () => { if (model) root.dispatchEvent(new CustomEvent('ddn-view-madi', { bubbles: true, detail: model.moments[at].madi })); });
  return function show(run) {
    const frame = run?.status === 'completed' && !run.currentEditorDifferent ? run.frames.at(-1) : null;
    const next = frame ? buildMotion(frame.public_observation_table_projection, binding, observationCellDisplay) : null;
    if (!next) {
      root.hidden = true;
      root.replaceChildren();
      model = null; runId = null; parts = null; drawnWidth = 0;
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
    build();
    select(0);
  };
}
