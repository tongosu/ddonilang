// UI-local binding, not a new engine or storage schema.
// The caller supplies verified fingerprints from the existing source/data/lock/runtime boundary.
const fields = ['project', 'source', 'data', 'lock', 'engine'];
const identityKey = identity => {
  if (!identity || !fields.every(key => typeof identity[key] === 'string' && identity[key].length)) return null;
  return JSON.stringify(fields.map(key => identity[key]));
};
const copy = value => value == null ? null : structuredClone(value);

export function createResultGate(readBinding, changed = () => {}) {
  let serial = 0, pending = null, accepted = null, previous = null, latestFailure = null;
  const liveBinding = () => { try { return readBinding(); } catch { return null; } };
  const same = candidate => {
    const key = identityKey(liveBinding());
    return Boolean(key && candidate && candidate.key === key);
  };
  function snapshot() {
    const current = same(accepted) ? accepted : null;
    const candidate = current ? previous : (accepted ?? previous);
    const old = candidate?.binding.project === liveBinding()?.project ? candidate : null;
    return { current: copy(current?.result), previous: copy(old?.result), running: Boolean(pending && same(pending)), failure: copy(latestFailure), canExport: Boolean(current) };
  }
  function notify() { changed(snapshot()); }
  function retireCurrent() {
    if (accepted) previous = accepted;
    accepted = null;
  }
  function contextChanged() {
    const live = liveBinding();
    if ((accepted || previous || pending) && live?.project !== (pending ?? accepted ?? previous).binding.project) {
      accepted = null; previous = null; pending = null; latestFailure = null;
    } else {
      if (accepted && !same(accepted)) retireCurrent();
      if (pending && !same(pending)) pending = null;
      if (latestFailure && latestFailure.key !== identityKey(live)) latestFailure = null;
    }
    notify();
  }
  function begin() {
    contextChanged();
    const binding = liveBinding(), key = identityKey(binding);
    if (!key) return null;
    retireCurrent();
    latestFailure = null;
    pending = { token: ++serial, key, binding: copy(binding) };
    notify();
    return pending.token;
  }
  // The completion must carry the captured binding and the actual, verified result.
  function complete(token, binding, result) {
    const key = identityKey(binding);
    if (!pending || token !== pending.token || key !== pending.key || !same(pending)) return false;
    if (!result || typeof result.stateHash !== 'string' || !result.stateHash.length || !Array.isArray(result.rows) || !result.rows.every(row => typeof row.label === 'string' && typeof row.display === 'string') || typeof result.totalDisplay !== 'string') return false;
    accepted = { ...pending, result: copy(result) };
    pending = null; latestFailure = null; notify(); return true;
  }
  function fail(token, binding, diagnostic) {
    if (!pending || token !== pending.token || identityKey(binding) !== pending.key || !same(pending)) return false;
    latestFailure = { key: pending.key, diagnostic: copy(diagnostic) };
    pending = null; notify(); return true;
  }
  function exportCurrent(write) {
    // Check at the operation boundary, not only at button rendering time.
    contextChanged();
    if (!same(accepted) || typeof write !== 'function') return false;
    write(copy(accepted.result));
    return true;
  }
  return { snapshot, contextChanged, begin, complete, fail, exportCurrent };
}

export function mountResultView(root, { readBinding, writeCurrent, formatEvidence }) {
  const doc = root.ownerDocument;
  const resultSection = root.querySelector('[data-water-result]');
  const inputSection = root.querySelector('[data-water-input]');
  const narrow = doc.defaultView.matchMedia('(max-width:720px)');
  const status = root.querySelector('[data-water-status]');
  const tableBody = root.querySelector('[data-water-summary]');
  const total = root.querySelector('[data-water-total]');
  const evidence = root.querySelector('[data-water-evidence]');
  const exportButton = root.querySelector('[data-water-export]');
  const failure = root.querySelector('[data-water-failure]');
  const gate = createResultGate(readBinding, state => render(state));
  function render(state) {
    const result = state.current ?? state.previous;
    resultSection.hidden = !result;
    root.dataset.resultState = state.current ? 'current' : state.previous ? 'previous' : state.running ? 'running' : 'empty';
    status.textContent = state.current ? '현재 결과' : state.previous ? '지난 결과 · 다시 실행 필요' : state.running ? '계산 중' : '자료를 확인한 뒤 실행하세요.';
    tableBody.replaceChildren();
    total.textContent = '';
    evidence.replaceChildren();
    if (result) {
      for (const row of result.rows) {
        const tr = doc.createElement('tr');
        for (const value of [row.label, row.display]) {
          const td = doc.createElement('td'); td.textContent = value; tr.append(td);
        }
        tableBody.append(tr);
      }
      total.textContent = result.totalDisplay;
      if (formatEvidence) formatEvidence(evidence, result);
    }
        // Reorder the real DOM so visual and keyboard order remain aligned.
    const first = narrow.matches && result ? resultSection : inputSection;
    if (root.firstElementChild !== first) {
      const active = doc.activeElement;
      root.prepend(first);
      if (active && root.contains(active)) active.focus({ preventScroll: true });
    }
    exportButton.disabled = !state.canExport;
    failure.textContent = state.failure?.diagnostic?.message ?? '';
    failure.hidden = !failure.textContent;
  }
  exportButton.addEventListener('click', () => gate.exportCurrent(writeCurrent));
  narrow.addEventListener('change', () => render(gate.snapshot()));
  render(gate.snapshot());
  return gate;
}

