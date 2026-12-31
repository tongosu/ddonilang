// 예전 모습 하나와, 바로 그 원문으로 나온 실행 결과를 잇는다. 읽기만 하고 다시 실행하지 않는다.
// 끝나거나 멈춘 실행은 따로 둔 저장소에 남긴다. 도는 중인 것은 이 창의 기억에만 있다.
import { extractHumanOutputTextsFromState } from '../seamgrim_runtime_state.js';
import { observationCellDisplay } from './authored_bogae_renderer.js';
import { committedObservationRows } from './committed_observation_display.mjs';
import { currentDisplayLocale, uiMessage } from './display_locale.js';
import { readResults, storeResult } from './work_copy_results_store.mjs';

const lengthLimit = 20000, runLimit = 10;
const shorten = text => ({ text: text.slice(0, lengthLimit), cut: text.length > lengthLimit });
const filesOf = context => new Map(context.projectSource?.files?.length
  ? context.projectSource.files.map(file => [file.path, file.utf8_text]) : [[context.documentId, context.source]]);
/** 잠금글은 실행하면서 새로 셈할 수 있어 견주지 않는다. 나머지는 파일 이름과 글자가 모두 같아야 한다. */
const sameSource = (copy, context) => {
  const ran = filesOf(context), kept = copy.files.filter(file => file.path !== 'ddn.lock');
  return copy.profile === context.profile && kept.length === [...ran.keys()].filter(path => path !== 'ddn.lock').length
    && kept.every(file => ran.get(file.path) === file.source);
};

// 엔진이 준 까닭에서 사람이 읽을 글만 고른다. 새 까닭을 짓지 않는다.
function reasonOf(text) {
  const start = text.indexOf('{');
  if (start < 0) return text;
  try { return String(JSON.parse(text.slice(start)).message || text); } catch { return text; }
}
function outputOf(record) {
  const frame = record.frames.at(-1);
  const texts = (frame?.human_output_display ? extractHumanOutputTextsFromState(frame) : undefined)
    ?? record.sourceOnlyResult?.output_log_texts ?? frame?.output_display?.texts;
  if (!Array.isArray(texts)) return { text: '', madi: null };
  // 글마다 나온 마디. 엔진이 준 줄과 하나하나 맞을 때만 쓰고, 아니면 모른다고 둔다.
  const shown = frame?.output_display, rows = shown?.rows;
  const known = Array.isArray(rows) && shown.world_state_hash === frame.state_hash && rows.length === texts.length
    && rows.every((row, i) => row.text === shown.texts?.[i] && Number.isSafeInteger(row.madi));
  return { text: texts.join('\n'), madi: known ? texts.flatMap((text, i) => Array(String(text).split('\n').length).fill(rows[i].madi)) : null };
}
/** 화면 말이 바뀌어도 읽을 수 있게 이름, 값, 단위를 따로 둔다. */
function valuesOf(record) {
  const rows = [];
  let length = 0;
  for (const frame of record.frames) {
    // 모형은 한 번에 끝난다. 엔진은 끝난 뒤의 번호를 주고, 표의 줄에는 그 실행의 마디를 적는다.
    const madi = frame.model_execution ? frame.public_observation_table_projection?.tables?.[0]?.rows?.[0]?.committed_madi : frame.tick_id;
    for (const row of committedObservationRows({ wasm_state: frame, state_hash: frame.state_hash, madi })) {
      const cells = row.cells.map((cell, index) => {
        const column = row.columns[index], shown = observationCellDisplay(cell, column);
        return { name: String(column.label ?? column.identity?.name ?? ''),
          value: typeof shown === 'string' ? shown : JSON.stringify(shown) ?? '', unit: String(column.unit ?? '') };
      });
      length += cells.reduce((sum, cell) => sum + cell.name.length + cell.value.length + cell.unit.length, 0);
      if (length > lengthLimit) return { rows, cut: true };
      rows.push({ madi: row.committed_madi, cells });
    }
  }
  return { rows, cut: false };
}
const cellText = ({ name, value, unit }) => `${name} ${value}${unit && !value.includes('@') ? `@${unit}` : ''}`;

export function createCopyResults({ version = () => '', finished = () => {} } = {}) {
  const kept = new Map(), runs = new Map(), owners = new WeakMap(), saving = new Set();
  let running = null;
  /** 남긴 바로 그 순간에 부른다. fresh가 아니면 전부터 있던 것이라 그 앞의 일은 모른다. */
  function noteCopy({ copy, fresh, projectId, reason }) {
    if (!kept.has(copy.id)) kept.set(copy.id, { copy, runs: [], fresh, asked: false });
    const entry = kept.get(copy.id);
    entry.projectId = projectId;
    if (reason === 'run') entry.asked = true;
    entry.at = performance.now();
  }
  // 남기지 못해도 실행은 막지 않는다. 그때는 목록이 "창을 닫으면 사라진다"고 말한다.
  function save(run) {
    if (!run.copyId) return;
    const work = storeResult(run).catch(() => {}).finally(() => saving.delete(work));
    saving.add(work);
  }
  const stop = () => { if (running?.state === 'running') { running.state = 'stopped'; save(running); } running = null; };
  function observe(record) {
    if (!record) { stop(); return; }
    if (!runs.has(record.id)) {
      stop();
      const entry = [...kept.values()].filter(item => item.projectId === record.context.projectId && sameSource(item.copy, record.context))
        .sort((a, b) => b.at - a.at)[0];
      // 고치지 않은 원문은 예전 모습을 남기지 않는다. 그 실행도 이 창에서는 견줄 수 있게 기억하되 저장하지 않는다.
      const run = { id: crypto.randomUUID(), copyId: entry?.copy.id, copySha256: entry?.copy.sha256, version: version(),
        at: Date.now(), state: 'running', madi: 0, output: shorten(''), values: { rows: [], cut: false }, message: '',
        settings: shorten((record.context.controls ?? []).map(control => `${control.name} ${control.value}`).join(', ')) };
      runs.set(record.id, run);
      owners.set(run, { projectId: record.context.projectId, copy: { files: [...filesOf(record.context)].map(([path, source]) => ({ path, source })) } });
      running = run;
      if (entry) { entry.runs.push(run); if (entry.runs.length > runLimit) entry.runs.shift(); running = run; }
    }
    const run = runs.get(record.id);
    if (!run || run.state !== 'running') return;
    run.madi = record.completedMadi;
    if (record.status === 'running') return;
    // 멈춘 실행의 값은 끝난 결과로 오해할 수 있어 까닭만 적는다.
    let outputMadi = null;
    if (record.status === 'completed') {
      try { const output = outputOf(record); run.output = shorten(output.text); outputMadi = output.madi; run.values = valuesOf(record); run.state = 'done'; }
      catch { outputMadi = null; run.output = shorten(''); run.values = { rows: [], cut: false }; run.state = 'unreadable'; }
    } else {
      run.message = shorten(reasonOf(String(record.error ?? record.watchdogNotice ?? '')).trim()).text;
      run.state = 'stopped';
    }
    running = null;
    save(run);
    // 출력의 마디는 이 창에서 견줄 때만 쓴다. 저장하는 꼴은 바꾸지 않는다.
    if (run.state === 'done') { const { copy, projectId } = owners.get(run); finished({ ...run, outputMadi }, copy, projectId); }
  }
  const line = (tag, text, name) => { const element = document.createElement(tag); element.textContent = text; if (name) element.dataset.copyResult = name; return element; };
  const long = ({ text, cut }) => cut ? `${text}\n${uiMessage('copies.result.cut')}` : text;
  function describeRun(run, time, stored) {
    const details = document.createElement('details');
    details.dataset.copyResult = run.state; details.dataset.stored = String(stored);
    details.append(line('summary', [time.format(run.at), run.version, uiMessage(`copies.result.${run.state}`, { madi: run.madi })].filter(Boolean).join(' · ')));
    if (!stored && run.state !== 'running') details.append(line('p', uiMessage('copies.result.notKept')));
    if (run.settings.text) details.append(line('p', uiMessage('copies.result.settings', { settings: long(run.settings) })));
    if (run.message) details.append(line('p', run.message));
    if (run.state === 'done') {
      const values = long({ cut: run.values.cut, text: run.values.rows.map(row =>
        `${uiMessage('copies.result.madi', { madi: row.madi })} ${row.cells.map(cellText).join(' · ')}`).join('\n') });
      if (run.output.text) details.append(line('pre', long(run.output), 'output'));
      if (values) details.append(line('pre', values, 'values'));
      if (!run.output.text && !values) details.append(line('p', uiMessage('copies.result.empty')));
    }
    return details;
  }
  async function describe(copy, intact) {
    if (!intact) return [];
    await Promise.allSettled([...saving]);
    const entry = kept.get(copy.id), box = document.createElement('section');
    box.className = 'work-copies-result';
    const stored = await readResults(copy).catch(() => null), ids = new Set(stored?.map(item => item.id));
    if (!stored) box.append(line('p', uiMessage('copies.result.closed'), 'closed'));
    const all = [...(stored ?? []).map(item => ({ ...item, stored: true })),
      ...(entry?.runs ?? []).filter(run => !ids.has(run.id)).map(run => ({ at: run.at, result: run, stored: false }))].sort((a, b) => b.at - a.at);
    const time = new Intl.DateTimeFormat(currentDisplayLocale(), { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' });
    for (const item of all) {
      let shown;
      try { shown = item.result && describeRun(item.result, time, item.stored); } catch { shown = null; }
      box.append(shown ?? line('p', `${time.format(item.at)} · ${uiMessage('copies.result.unreadable')}`, 'unreadable'));
    }
    if (!all.length && stored) {
      // 이 창에서 처음 남겼고 실행을 시작한 적이 없을 때만 "실행하지 않음"이라고 말할 수 있다.
      const never = entry?.fresh && !entry.asked;
      box.append(line('p', uiMessage(never ? 'copies.result.never' : 'copies.result.none'), never ? 'never' : 'none'));
    }
    return [box];
  }
  return { noteCopy, observe, describe };
}
