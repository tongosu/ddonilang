const textMetrics = [
  'direction', 'fontFamily', 'fontSize', 'fontStyle', 'fontWeight', 'letterSpacing',
  'lineHeight', 'tabSize', 'whiteSpace', 'wordBreak', 'overflowWrap', 'textAlign',
  'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft',
];

export function installSourceDiagnosticUnderline(editor) {
  const doc = editor.ownerDocument;
  const win = doc.defaultView;
  const parent = editor.parentElement;
  const layer = doc.createElement('div');
  const ink = doc.createElement('div');
  layer.className = 'cleanup-diagnostic-underline';
  layer.setAttribute('aria-hidden', 'true');
  layer.hidden = true;
  layer.append(ink);
  editor.after(layer);

  const events = new AbortController();
  const listener = { signal: events.signal };
  let renderedSource;
  let composing = false;
  function clear() {
    renderedSource = undefined;
    layer.hidden = true;
    ink.replaceChildren();
  }
  function syncScroll() {
    ink.style.transform = `translate(${-editor.scrollLeft}px, ${-editor.scrollTop}px)`;
  }
  function layout() {
    if (renderedSource === undefined) return;
    if (renderedSource !== editor.value) { clear(); return; }
    const box = editor.getBoundingClientRect();
    const shell = parent.getBoundingClientRect();
    const style = win.getComputedStyle(editor);
    Object.assign(layer.style, {
      left: box.left - shell.left - parent.clientLeft + editor.clientLeft + 'px',
      top: box.top - shell.top - parent.clientTop + editor.clientTop + 'px',
      width: editor.clientWidth + 'px',
      height: editor.clientHeight + 'px',
    });
    for (const key of textMetrics) ink.style[key] = style[key];
    syncScroll();
  }
  editor.addEventListener('input', clear, listener);
  editor.addEventListener('scroll', syncScroll, listener);
  editor.addEventListener('compositionstart', () => { composing = true; clear(); }, listener);
  editor.addEventListener('compositionend', () => { composing = false; clear(); }, listener);
  const resize = new win.ResizeObserver(layout);
  resize.observe(editor);
  return {
    render(ranges) {
      clear();
      if (composing || !ranges.length) return;
      const source = editor.value;
      const merged = [];
      for (const {start, end} of [...ranges].sort((a, b) => a.start - b.start)) {
        if (start === end) continue;
        const previous = merged.at(-1);
        if (previous && start <= previous.end) previous.end = Math.max(previous.end, end);
        else merged.push({start, end});
      }
      if (!merged.length) return;
      const fragment = doc.createDocumentFragment();
      let cursor = 0;
      for (const {start, end} of merged) {
        fragment.append(source.slice(cursor, start));
        const span = doc.createElement('span');
        span.textContent = source.slice(start, end);
        fragment.append(span);
        cursor = end;
      }
      fragment.append(source.slice(cursor));
      if (source.endsWith('\n')) fragment.append('\u200b');
      ink.append(fragment);
      renderedSource = source;
      layout();
      layer.hidden = false;
    },
    dispose() {
      events.abort();
      resize.disconnect();
      layer.remove();
    },
  };
}
