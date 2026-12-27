// 원문 칸에서 줄마다 몇 줄로 접히는지 잰다. 원문 칸은 건드리지 않는다.
let mirror = null;
export function wrappedRows(editor) {
  const lines = editor.value.split('\n');
  const style = getComputedStyle(editor), width = editor.clientWidth;
  // 아주 긴 원문은 재지 않는다. 글자를 칠 때마다 느려지면 안 된다.
  if (!width || lines.length > 1500 || editor.value.length > 100000) return null;
  if (!mirror) {
    mirror = document.createElement('div');
    mirror.setAttribute('aria-hidden', 'true');
    mirror.style.cssText = 'position:absolute;left:-99999px;top:0;visibility:hidden;height:auto;border:0;pointer-events:none;contain:content';
    document.body.append(mirror);
  }
  for (const name of ['fontFamily', 'fontSize', 'fontWeight', 'lineHeight', 'letterSpacing', 'tabSize', 'whiteSpace', 'wordBreak', 'overflowWrap', 'lineBreak']) mirror.style[name] = style[name];
  mirror.style.boxSizing = 'border-box';
  mirror.style.width = width - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight) + 'px';
  mirror.replaceChildren(...lines.map(line => {
    const row = document.createElement('div');
    row.textContent = line || ' ';
    return row;
  }));
  const height = parseFloat(style.lineHeight) || 22.4;
  const rows = [...mirror.children].map(row => Math.max(1, Math.round(row.getBoundingClientRect().height / height)));
  mirror.replaceChildren();
  return { rows, height, total: rows.reduce((sum, count) => sum + count, 0) };
}
