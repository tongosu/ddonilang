import { appendLearningNumber, learningNumber } from './inquiry_number.mjs';

const ns = 'http://www.w3.org/2000/svg';
const node = (name, text) => {
  const el = document.createElement(name);
  if (text !== undefined) el.textContent = text;
  return el;
};
const svgPart = (name, attributes) => {
  const el = document.createElementNS(ns, name);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  return el;
};
const output = record => record.frames.at(-1)?.output_display?.texts ?? [];
const hasUntypedJapaneseOutput = record => record.context.profile === 'v1-core-v25-ja-base-r1';
const colors = ['#2753a6', '#a2381b'];

function sharedGraph(group, previous, current) {
  if (hasUntypedJapaneseOutput(previous) || hasUntypedJapaneseOutput(current)) {
    group.append(node('p', '출력의 씨를 확인할 수 없어 원문 그대로 비교합니다.'));
    return;
  }
  const values = [previous, current].map(record => output(record).map(text => learningNumber(text)));
  const points = values.flat();
  if (!points.length || points.some(x => !x || !Number.isFinite(x.plotValue))
      || new Set(points.map(x => x.unit)).size !== 1
      || values[0].length !== values[1].length) {
    group.append(node('p', '같은 축으로 비교할 수 있는 숫자 출력이 없습니다.'));
    return;
  }
  const numbers = points.map(x => x.plotValue);
  const min = Math.min(0, ...numbers);
  const max = Math.max(1, ...numbers);
  const x = index => points.length === 2 ? 164 : 36 + index * 248 / (values[0].length - 1);
  const y = v => 122 - (v - min) * 94 / (max - min);
  const chart = svgPart('svg', { viewBox: '0 0 300 145', role: 'img',
    'aria-label': '직전 실행과 지금 실행의 숫자 출력 그래프. 같은 축을 사용합니다.' });
  chart.append(svgPart('path', { d: 'M36 20 V122 H284', fill: 'none', stroke: '#64746c' }));
  for (const [index, series] of values.entries()) {
    const dots = series.map((value, i) => [x(i), y(value.plotValue)]);
    if (dots.length > 1) chart.append(svgPart('polyline', { points: dots.map(p => p.join(',')).join(' '),
      stroke: colors[index], 'stroke-width': 2, fill: 'none', ...(index === 0 ? {'stroke-dasharray':'5 3'} : {}) }));
    for (const [cx, cy] of dots) chart.append(svgPart('circle', { cx, cy, r: index === 0 ? 6 : 3,
      stroke: colors[index], 'stroke-width': 2, fill: index === 0 ? 'none' : colors[index] }));
  }
  group.append(node('p', '가로축: 출력 순서 · 세로축: 출력값' + (points[0].unit ? ' (' + points[0].unit + ')' : '')),
    chart, node('p', '파랑 원·점선: 직전 실행 · 갈색 점·실선: 지금 실행'));
}

function card(label, record) {
  const el = node('article');
  el.append(node('h3', label));
  if (record.context.controls?.length) {
    const controls = node('ul');
    for (const control of record.context.controls) {
      const item = node('li', control.name + ' ');
      appendLearningNumber(item, String(control.value));
      controls.append(item);
    }
    el.append(controls);
  }
  const items = node('ol');
  for (const text of output(record)) {
    const item = node('li');
    if (hasUntypedJapaneseOutput(record)) item.textContent = text;
    else appendLearningNumber(item, text);
    items.append(item);
  }
  el.append(items);
  return el;
}

export function mountInquiryComparison(root) {
  const region = node('section');
  region.dataset.testid = 'inquiry-comparison';
  region.setAttribute('aria-label','직전 실행과 지금 실행');
  region.hidden = true;
  root.querySelector('[data-temp=output]').after(region);
  let before = null, current = null;

  return function observe(record) {
    if (!record || record.currentEditorDifferent || (current && current.context.revision !== record.context.revision)) {
      before = current = null;
    }
    if (record?.status !== 'completed' || record.currentEditorDifferent || record.id === current?.id) {
      if (record?.status === 'running' || record?.status === 'failed' || !current) region.hidden = true;
      return;
    }
    before = current;
    current = record;
    if (!before) return;
    region.replaceChildren(node('h2','실행 비교'));
    const group = node('div');
    group.className = 'inquiry-output-pair';
    group.append(card('직전 실행', before), card('지금 실행', current));
    region.append(group);
    const graph = node('figure');
    graph.append(node('figcaption', '같은 축의 그래프'));
    sharedGraph(graph, before, current);
    region.append(graph);
    region.hidden = false;
  };
}
