import {createRuntimeBridgeV1} from '../../ui/runtime/runtime_bridge.js';
import {renderAuthoredBogae, observationCellDisplay} from '../../ui/workbench/authored_bogae_renderer.js';
import {createTaxPairController, observationTable, compareObservations} from './controller.mjs';

const byId = id => document.getElementById(id);
const bridge = createRuntimeBridgeV1();
const downloads = {};
let controller;
const viewportObserver = new ResizeObserver(entries => {
  for (const {target} of entries) target.scrollLeft = (target.scrollWidth - target.clientWidth) / 2;
});
document.querySelectorAll('.canvas-scroll').forEach(element => viewportObserver.observe(element));
const phases = {NOT_PRODUCED: '아직 계산하지 않음', EDITING: '원문 수정 중',
  CALCULATING: '계산 중', PRODUCER_RETURNED: '현재 원문 계산 완료', FAILED: '계산하지 못함'};
const cellText = (cell, column) => observationCellDisplay(cell, column) + (column.unit ? ` ${column.unit}` : '');
function tableElement(headers, rows) {
  const table = document.createElement('table');
  if (headers) {
    const thead = table.createTHead(), tr = thead.insertRow();
    for (const header of headers) { const th = document.createElement('th'); th.scope = 'col'; th.textContent = header; tr.append(th); }
  }
  const body = table.createTBody();
  for (const values of rows) {
    const tr = body.insertRow();
    values.forEach((value, index) => {
      const cell = index === 0 ? document.createElement('th') : document.createElement('td');
      if (index === 0) cell.scope = 'row';
      cell.textContent = value; tr.append(cell);
    });
  }
  return table;
}
function paint(slot, report) {
  const canvas = byId(`scene-${slot}`), ctx = canvas.getContext('2d');
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  canvas.dataset.renderer = '';
  if (!report) return;
  const metadata = renderAuthoredBogae(ctx, canvas.width, canvas.height, report);
  canvas.dataset.renderer = metadata?.data_source ?? '';
}
function render(state) {
  for (const slot of ['A', 'B']) {
    const item = state[slot];
    byId(`status-${slot}`).textContent = item.error || phases[item.phase];
    byId(`status-${slot}`).dataset.phase = item.phase;
    byId(`run-${slot}`).disabled = ['EDITING', 'CALCULATING'].includes(item.phase);
    byId(`demand-${slot}`).disabled = item.phase === 'EDITING';
    byId(`demand-${slot}`).value = item.demand;
    const previous = downloads[slot];
    if (!previous || previous.artifact !== item.artifact) {
      if (previous) URL.revokeObjectURL(previous.url);
      const url = URL.createObjectURL(new Blob([item.artifact], {type: 'application/json'}));
      downloads[slot] = {artifact: item.artifact, url}; byId(`source-${slot}`).href = url;
    }
    paint(slot, item.report);
    const host = byId(`table-${slot}`); host.replaceChildren();
    if (item.report) {
      const table = observationTable(item.report);
      host.append(tableElement(null, table.columns.map((column, index) => [
        column.label, cellText(table.rows[0].cells[index], column),
      ])));
    }
  }
  const host = byId('comparison'); host.replaceChildren();
  if (!state.A.report || !state.B.report) {
    host.textContent = 'A와 B를 각각 계산하면 관찰값을 비교할 수 있습니다.';
    return;
  }
  try {
    const rows = compareObservations(state.A.report, state.B.report);
    const table = tableElement(['관찰', 'A', 'B', '값 비교'], rows.map(row => [row.column.label,
      cellText(row.A, row.column), cellText(row.B, row.column),
      row.comparison === 'same' ? '같음' : row.comparison === 'different' ? '다름' : '비교 안 함']));
    [...table.tBodies[0].rows].forEach((tr, index) => tr.cells[3].dataset.comparison = rows[index].comparison);
    host.append(table);
  } catch (error) { host.textContent = error.message; }
}
try {
  const artifacts = Object.fromEntries(await Promise.all(['A', 'B'].map(async slot => {
    const response = await fetch(`예제/${slot}.작품.json`);
    if (!response.ok) throw new Error(`${slot} 원문을 열지 못했습니다 (${response.status}).`);
    return [slot, await response.text()];
  })));
  controller = createTaxPairController({bridge, artifacts});
  controller.subscribe(render);
  for (const slot of ['A', 'B']) {
    byId(`run-${slot}`).addEventListener('click', () => controller.calculate(slot));
    byId(`demand-${slot}`).addEventListener('change', event => controller.changeDemand(slot, event.target.value));
  }
  byId('load-state').textContent = '';
} catch (error) { byId('load-state').textContent = error.message; }
window.addEventListener('pagehide', () => {
  viewportObserver.disconnect();
  controller?.dispose();
  for (const item of Object.values(downloads)) URL.revokeObjectURL(item.url);
});
