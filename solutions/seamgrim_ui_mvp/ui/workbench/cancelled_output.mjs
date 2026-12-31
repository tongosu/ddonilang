export function appendCancelledOutput(container, frame, labelText = '취소된 글') {
  const state = frame?.wasm_state;
  const groups = state?.cancelled_output_texts;
  if (!state?.state_hash || frame.state_hash !== state.state_hash || frame.madi !== state.tick_id
      || !Array.isArray(groups) || !groups.every(group => Array.isArray(group) && group.length
        && group.every(text => typeof text === "string"))) return;
  for (const group of groups) {
    const details = document.createElement("details");
    const label = document.createElement("summary");
    label.textContent = labelText;
    details.append(label);
    for (const text of group) {
      const line = document.createElement("div");
      line.textContent = text;
      line.style.whiteSpace = "pre-wrap";
      details.append(line);
    }
    container.append(details);
  }
}

// Only the current frame's presentation belongs here, not the saved output.
const labels = {ko:'취소된 글', ja:'取り消された出力', en:'Cancelled output'};
const displayed = new WeakMap();
export function showCancelledOutput(anchor, state, locale = 'ko') {
  const label = labels[locale] ?? labels.ko;
  const previous = displayed.get(anchor);
  if (previous?.state === state && previous.label === label) return;
  previous?.box.remove();
  displayed.delete(anchor);
  if (!state?.cancelled_output_texts) return;
  const box = document.createElement('div');
  appendCancelledOutput(box, {wasm_state:state, state_hash:state.state_hash, madi:state.tick_id}, label);
  if (!box.childElementCount) return;
  anchor.after(box);
  displayed.set(anchor, {state, label, box});
}
