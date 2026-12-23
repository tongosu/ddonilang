import {createRuntimeBridgeV1} from '/ui/runtime/runtime_bridge.js';
import {renderAuthoredBogae, observationCellDisplay} from '/ui/workbench/authored_bogae_renderer.js';
import {createNotebookReproductionPair} from '/ui/workbench/persistence/notebook_source.js';
import {createProjectNavigation} from '/ui/workbench/project_navigation.js';
import {createTaxReproductionSession, demandFromSource} from './두실험.mjs';
import {observationTable} from './생산자.mjs';

const byId = id => document.getElementById(id);
const slots = ['A', 'B'];
const bridge = createRuntimeBridgeV1();
const controller = createTaxReproductionSession({bridge, createPair: createNotebookReproductionPair});
const navigation = createProjectNavigation({state: {myWorkRows: []}, MY_WORK_INDEX_KEY: 'seamgrim.workbench.my_work_index.v1'});
let sources = null, notice = '', acting = false;
const cellText = (cell, column) => observationCellDisplay(cell, column) + (column.unit ? ` ${column.unit}` : '');
const observer = new ResizeObserver(entries => {
  for (const {target} of entries) target.scrollLeft = (target.scrollWidth - target.clientWidth) / 2;
});
document.querySelectorAll('.canvas-scroll').forEach(element => observer.observe(element));

function savedChoices() {
  return navigation.readMyWorkIndex().filter(row => row.origin_kind === 'native_source' && row.native_source_locator);
}
function refreshChoices() {
  const rows = savedChoices();
  for (const slot of slots) {
    const select = byId(`saved-${slot}`), previous = select.value;
    select.replaceChildren(new Option('내 작업에서 선택', ''));
    for (const row of rows) select.add(new Option(`${row.title} · ${row.project_id.slice(0, 12)}`, row.project_id));
    select.value = rows.some(row => row.project_id === previous) ? previous : '';
  }
}
function tableElement(headers, rows) {
  const table = document.createElement('table');
  if (headers) {
    const tr = table.createTHead().insertRow();
    for (const header of headers) { const th = document.createElement('th'); th.scope = 'col'; th.textContent = header; tr.append(th); }
  }
  const body = table.createTBody();
  for (const values of rows) {
    const tr = body.insertRow();
    values.forEach((value, index) => {
      const cell = document.createElement(index === 0 ? 'th' : 'td');
      if (index === 0) cell.scope = 'row';
      cell.textContent = value; tr.append(cell);
    });
  }
  return table;
}
function render(state) {
  const busy = acting || state.courseBusy;
  byId('prepare').disabled = busy || !sources || Boolean(state.experiments.A.projectId);
  byId('save').disabled = busy || slots.some(slot => !state.experiments[slot].sourceProjectText);
  byId('open').disabled = busy || slots.some(slot => !byId(`saved-${slot}`).value);
  for (const slot of slots) {
    const item = state.experiments[slot], ready = Boolean(item.sourceProjectText);
    byId(`saved-${slot}`).disabled = busy;
    byId(`run-${slot}`).disabled = busy || !ready;
    byId(`demand-${slot}`).disabled = busy || !ready;
    if (ready) byId(`demand-${slot}`).value = demandFromSource(item.sourceProjectText);
    const status = byId(`status-${slot}`);
    status.dataset.phase = item.resultStatus;
    status.textContent = item.report ? '현재 원문 계산 완료 · 새 결과' : '아직 계산하지 않음';
    byId(`stored-${slot}`).textContent = !ready ? '준비 전' : item.currentSourceSaved ? '현재 원문 Native 보관 확인' : '현재 원문 미보관';
    const canvas = byId(`scene-${slot}`), ctx = canvas.getContext('2d');
    ctx.clearRect(0, 0, canvas.width, canvas.height); canvas.dataset.renderer = '';
    if (item.report) canvas.dataset.renderer = renderAuthoredBogae(ctx, canvas.width, canvas.height, item.report)?.data_source ?? '';
    const host = byId(`table-${slot}`); host.replaceChildren();
    if (item.report) {
      const table = observationTable(item.report);
      host.append(tableElement(null, table.columns.map((column, index) => [column.label, cellText(table.rows[0].cells[index], column)])));
    }
  }
  const comparison = byId('comparison'); comparison.replaceChildren();
  if (slots.every(slot => state.experiments[slot].report)) {
    try {
      const rows = controller.compare();
      const table = tableElement(['관찰', 'A', 'B', '값 비교'], rows.map(row => [row.column.label, cellText(row.A, row.column), cellText(row.B, row.column), row.comparison === 'same' ? '같음' : row.comparison === 'different' ? '다름' : '비교 안 함']));
      [...table.tBodies[0].rows].forEach((tr, index) => tr.cells[3].dataset.comparison = rows[index].comparison);
      comparison.append(table);
    } catch (error) { comparison.textContent = error.message; }
  } else comparison.textContent = 'A와 B를 각각 계산하면 관찰값을 비교할 수 있습니다.';
  byId('save-state').dataset.saved = String(state.bothSourcesSaved);
  byId('save-state').textContent = state.bothSourcesSaved ? '두 재현 원문 Native 보관 확인 · 과거 결과는 보관하지 않음' : '두 원문 보관 완료는 아직 확인되지 않음';
  byId('load-state').textContent = notice || state.courseError || '';
  byId('load-state').dataset.busy = String(busy);
}
async function action(fn) {
  if (acting) return;
  acting = true; notice = '처리 중'; render(controller.snapshot());
  try { notice = await fn() || ''; }
  catch (error) { notice = String(error.message ?? error); }
  finally { acting = false; render(controller.snapshot()); }
}
function rememberAcknowledged() {
  const state = controller.snapshot();
  // Preserve each real ACK even when a later slot fails, as the common host does.
  for (const slot of slots) if (state.confirmedThisAttempt[slot]) {
    const locator = state.locations[slot], projectId = state.experiments[slot].projectId;
    navigation.rememberMyWorkProject({projectId, title: `세금 부담 실험 ${slot}`, source: 'native_source', nativeLocator: locator});
  }
  refreshChoices();
  for (const slot of slots) if (state.confirmedThisAttempt[slot]) byId(`saved-${slot}`).value = state.experiments[slot].projectId;
}
controller.subscribe(render);
refreshChoices();
for (const slot of slots) {
  byId(`run-${slot}`).addEventListener('click', () => action(async () => { await controller.calculate(slot); return `${slot} 명시 계산 완료 · 새 결과`; }));
  byId(`demand-${slot}`).addEventListener('change', event => {
    const value = event.target.value;
    action(async () => { await controller.changeDemand(slot, value); return `${slot} 원문 수정 · 명시 계산 필요`; });
  });
  byId(`saved-${slot}`).addEventListener('change', () => render(controller.snapshot()));
}
byId('prepare').addEventListener('click', () => action(async () => { await controller.prepare(sources); return '두 실험 준비 완료 · 각각 계산하세요.'; }));
byId('save').addEventListener('click', () => action(async () => {
  let saveError = null;
  try { await controller.save(); } catch (error) { saveError = error; }
  try { rememberAcknowledged(); } catch { throw new Error('Native 보관 상태와 내 작업 목록 기록을 분리해 확인하세요. 목록 기록에 실패했습니다. 현재 화면을 닫지 마세요.'); }
  if (saveError) throw saveError;
  return '두 재현 원문 보관 완료 · 결과·세계 진행은 보관하지 않음';
}));
byId('open').addEventListener('click', () => action(async () => {
  const state = controller.snapshot();
  if (slots.some(slot => state.experiments[slot].sourceProjectText && !state.experiments[slot].currentSourceSaved)
      && !confirm('보관하지 않은 현재 실험 대신 선택한 두 보관본을 열까요?')) return '재열기 취소 · 현재 원문 유지';
  const rows = savedChoices(), receipts = {};
  for (const slot of slots) {
    const row = rows.find(row => row.project_id === byId(`saved-${slot}`).value);
    if (!row) throw new Error('내 작업의 Native 보관본을 선택하세요.');
    receipts[slot] = row.native_source_locator;
  }
  await controller.open(receipts);
  return '두 원문 재열기 완료 · 과거 결과 없음 · A/B 각각 명시 계산 필요';
}));
try {
  sources = Object.fromEntries(await Promise.all(slots.map(async slot => [slot, await Promise.all(['뿌리.또니', '앱.또니', '시장.또니'].map(async name => {
    const response = await fetch(`${slot}/${name}`);
    if (!response.ok) throw new Error(`${slot}의 ${name} 원문을 열지 못했습니다.`);
    return {path: name, text: await response.text()};
  }))])));
  notice = '두 실험을 준비하거나, 내 작업의 보관본을 선택하세요.';
} catch (error) { notice = error.message; }
render(controller.snapshot());
window.addEventListener('pagehide', () => { observer.disconnect(); controller.dispose(); }, {once: true});
